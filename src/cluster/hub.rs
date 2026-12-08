//! Password enrollment, authenticated work discovery and persistent worker agents.
//! PAKE authenticates enrollment; private worker keys never leave the worker.
use super::*;
use clap::Args;
use hmac::{Hmac, Mac};
use rcgen::{KeyPair, PKCS_ED25519};
use rustls::{ClientConnection, StreamOwned};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::{
    collections::{BTreeMap, HashSet},
    io::Write,
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const SCHEMA: &str = "ecdlp-participant/cluster-catalog/v1";
const JOIN: &str = "ecdlp-participant/cluster-enroll/v1";
const DISCOVER: &str = "ecdlp-participant/cluster-checkin/v1";
const MAX_JOBS: usize = 32;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    schema: String,
    connect: String,
    server_name: String,
    join_listen: SocketAddr,
    password_file: PathBuf,
    active: Option<String>,
    jobs: BTreeMap<String, PathBuf>,
}

#[derive(Args)]
pub struct Join {
    /// Coordinator's enrollment address, for example 192.168.1.10:7639
    #[arg(long)]
    connect: String,
    /// Omit to enter the password at a hidden prompt
    #[arg(long)]
    password_file: Option<PathBuf>,
    #[arg(long, default_value = "worker")]
    directory: PathBuf,
    #[arg(long, value_delimiter = ',', default_value = "0")]
    devices: Vec<usize>,
    #[arg(long, value_enum, default_value = "cuda")]
    backend: worker::Backend,
    /// Enroll and save settings without starting the worker
    #[arg(long)]
    no_start: bool,
    /// Optional total agent runtime; otherwise keep checking in until Ctrl+C
    #[arg(long, value_parser=clap::value_parser!(u64).range(1..))]
    seconds: Option<u64>,
}

#[derive(Args)]
pub struct Assign {
    #[arg(long)]
    config: Option<PathBuf>,
    /// Prepared cluster job directory; existing jobs remain available for replay
    #[arg(long, required_unless_present_any = ["pause","curve"], conflicts_with_all = ["pause","curve"])]
    job: Option<PathBuf>,
    /// Prepare today's puzzle and assign it without redistributing worker settings
    #[arg(long, value_parser=crate::parse_curve, conflicts_with="pause")]
    curve: Option<String>,
    #[arg(long, requires = "curve")]
    date: Option<String>,
    #[arg(long, requires = "curve")]
    beacon: Option<PathBuf>,
    #[arg(long, requires="curve", value_parser=clap::value_parser!(u32).range(1..=30))]
    dp_bits: Option<u32>,
    #[arg(long, conflicts_with = "curve")]
    pause: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Agent {
    pub connect: String,
    pub server_name: String,
    pub tls: PathBuf,
    pub state_dir: PathBuf,
    pub devices: Vec<usize>,
    pub backend: worker::Backend,
    pub seconds: Option<u64>,
    pub poll_seconds: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Greeting {
    schema: String,
    public_key: String,
    exchange: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    ca: String,
    certificate: String,
    connect: String,
    server_name: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    schema: String,
    job_id: Option<String>,
    status: Option<serde_json::Value>,
}

fn password(path: Option<&Path>) -> Result<Zeroizing<String>> {
    let value = if let Some(path) = path {
        String::from_utf8(tls::read_file(path)?)?
            .trim_end_matches(['\r', '\n'])
            .to_owned()
    } else {
        rpassword::prompt_password("Cluster password: ")?
    };
    if !(8..=128).contains(&value.len()) || value.contains(['\n', '\r', '\0']) {
        return Err("cluster passwords must be 8–128 UTF-8 bytes without newlines or NUL".into());
    }
    Ok(Zeroizing::new(value))
}
pub(super) fn validate_password_file(path: &Path) -> Result<()> {
    password(Some(path)).map(|_| ())
}

pub(super) fn initialize(
    directory: &Path,
    context: &Context,
    connect: String,
    host: String,
    join_listen: SocketAddr,
    supplied_password: Option<&Path>,
) -> Result<()> {
    let secret = if let Some(path) = supplied_password {
        password(Some(path))?
    } else {
        let mut bytes = [0; 24];
        getrandom::getrandom(&mut bytes).map_err(|e| e.to_string())?;
        Zeroizing::new(hex::encode(bytes))
    };
    tls::private_file(&directory.join("join-password.txt"), secret.as_bytes())?;
    crate::save_new(
        &directory.join("catalog.json"),
        &Catalog {
            schema: SCHEMA.into(),
            connect,
            server_name: host,
            join_listen,
            password_file: "join-password.txt".into(),
            active: Some(context.manifest.job_id.clone()),
            jobs: BTreeMap::from([(context.manifest.job_id.clone(), "job".into())]),
        },
    )?;
    Ok(())
}

fn load(path: &Path) -> Result<Catalog> {
    let catalog: Catalog = serde_json::from_slice(&tls::read_file(path)?)?;
    if catalog.schema != SCHEMA
        || catalog.jobs.is_empty()
        || catalog.jobs.len() > MAX_JOBS
        || catalog
            .active
            .as_ref()
            .is_some_and(|id| !catalog.jobs.contains_key(id))
    {
        return Err("invalid cluster catalog schema, active job or job count".into());
    }
    for id in catalog.jobs.keys() {
        if hex::decode(id)?.len() != 32 {
            return Err("invalid catalog job identity".into());
        }
    }
    Ok(catalog)
}
fn relative(path: &Path, value: &Path) -> PathBuf {
    if value.is_absolute() {
        value.to_owned()
    } else {
        path.parent().unwrap_or(Path::new(".")).join(value)
    }
}

pub(super) fn assign(args: Assign) -> Result<()> {
    let catalog_path = profile::catalog_path(args.config)?;
    let _lock = runtime::JobLock::acquire(&runtime::sidecar(&catalog_path, ".assignment.lock"))?;
    let mut catalog = load(&catalog_path)?;
    let directory = if let Some(curve) = args.curve {
        if catalog.jobs.len() >= MAX_JOBS {
            return Err("catalog holds 32 jobs; create a new cluster".into());
        }
        let root = catalog_path.parent().ok_or("catalog has no parent")?;
        let initial = Context::load(&root.join("job"))?;
        let id = CurveId::from_str(&curve).ok_or("unknown cluster curve")?;
        let context = prepare(Preparation {
            curve,
            handle: initial.manifest.job.handle,
            date: args.date,
            beacon: args.beacon,
            dp_bits: args.dp_bits.unwrap_or_else(|| default_dp(id)),
            max_points: initial.manifest.max_points,
            max_journal_bytes: initial.manifest.max_journal_bytes,
        })?;
        let directory = root.join("jobs").join(&context.manifest.job_id);
        super::initialize(&directory, &context)?;
        Some(directory)
    } else {
        args.job
    };
    catalog.active = if let Some(directory) = directory {
        let directory = directory.canonicalize()?;
        let context = Context::load(&directory)?;
        let id = context.manifest.job_id;
        if let Some(existing) = catalog.jobs.get(&id) {
            if relative(&catalog_path, existing).canonicalize()? != directory {
                return Err("this job identity already belongs to another directory".into());
            }
        } else {
            if catalog.jobs.len() >= MAX_JOBS {
                return Err(
                    "catalog holds 32 jobs; create a new cluster to retain bounded replay history"
                        .into(),
                );
            }
            // Keep jobs inside the cluster portable with the whole directory.
            // Explicit external job directories retain their absolute location.
            let stored = directory
                .strip_prefix(catalog_path.parent().ok_or("catalog has no parent")?)
                .map(Path::to_path_buf)
                .unwrap_or(directory);
            catalog.jobs.insert(id.clone(), stored);
        }
        Some(id)
    } else {
        None
    };
    runtime::atomic_json(&catalog_path, &catalog)?;
    println!(
        "{}",
        serde_json::json!({"active_job":catalog.active,"retained_jobs":catalog.jobs.len()})
    );
    Ok(())
}

fn tag(key: &[u8], role: &[u8], message: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(JOIN.as_bytes());
    mac.update(role);
    mac.update(message);
    mac.finalize().into_bytes().to_vec()
}
fn verify_tag(key: &[u8], role: &[u8], message: &[u8], actual: &[u8]) -> Result<()> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(JOIN.as_bytes());
    mac.update(role);
    mac.update(message);
    mac.verify_slice(actual)
        .map_err(|_| "cluster password authentication failed".into())
}
fn transcript(greeting: &[u8], exchange: &[u8]) -> Vec<u8> {
    let mut hash = Sha256::new();
    hash.update(greeting);
    hash.update(exchange);
    hash.finalize().to_vec()
}
fn validate_exchange(message: &[u8], role: u8) -> Result<()> {
    use curve25519_dalek::edwards::CompressedEdwardsY;
    if message.len() != 33 || message[0] != role {
        return Err("invalid enrollment exchange role/length".into());
    }
    let bytes: [u8; 32] = message[1..]
        .try_into()
        .map_err(|_| "invalid enrollment exchange")?;
    let point = CompressedEdwardsY(bytes)
        .decompress()
        .ok_or("invalid enrollment exchange point")?;
    if point.compress().to_bytes() != bytes || !point.is_torsion_free() || point.is_small_order() {
        return Err("enrollment exchange must be a canonical nonzero prime-order point".into());
    }
    Ok(())
}
fn enroll(
    socket: TcpStream,
    catalog: &Catalog,
    catalog_path: &Path,
    ca: &Path,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let mut io = tls::Socket::new(socket, stop)?;
    let raw = network::read_frame(&mut io, 1024)?;
    let hello: Greeting = serde_json::from_slice(&raw)?;
    if hello.schema != JOIN {
        return Err("unsupported cluster enrollment protocol".into());
    }
    let public = hex::decode(&hello.public_key)?;
    if public.len() != 32 {
        return Err("invalid enrollment public key".into());
    }
    let secret = password(Some(&relative(catalog_path, &catalog.password_file)))?;
    let (state, message) = Spake2::<Ed25519Group>::start_b(
        &Password::new(secret.as_bytes()),
        &Identity::new(hello.public_key.as_bytes()),
        &Identity::new(JOIN.as_bytes()),
    );
    drop(secret);
    let incoming = hex::decode(&hello.exchange)?;
    validate_exchange(&incoming, b'A')?;
    let key = state
        .finish(&incoming)
        .map_err(|_| "invalid enrollment exchange")?;
    let transcript = transcript(&raw, &message);
    network::write_frame(&mut io, &message)?;
    network::write_frame(&mut io, &tag(&key, b"server-confirm", &transcript))?;
    verify_tag(
        &key,
        b"client-confirm",
        &transcript,
        &network::read_frame(&mut io, 32)?,
    )?;
    // Only a confirmed password holder can request an identity from the private CA.
    let certificate = tls::enroll(ca, &public)?;
    let credentials = serde_json::to_vec(&Credentials {
        ca: hex::encode(tls::read_file(&ca.join("ca.der"))?),
        certificate: hex::encode(certificate),
        connect: catalog.connect.clone(),
        server_name: catalog.server_name.clone(),
    })?;
    network::write_frame(&mut io, &credentials)?;
    network::write_frame(&mut io, &tag(&key, b"credentials", &credentials))?;
    Ok(())
}

fn socket(address: &str, stop: Arc<AtomicBool>) -> Result<tls::Socket> {
    let mut last = std::io::Error::new(
        std::io::ErrorKind::ConnectionRefused,
        "no coordinator address connected",
    );
    for address in address.to_socket_addrs()?.take(8) {
        match TcpStream::connect_timeout(&address, Duration::from_secs(3)) {
            Ok(socket) => return tls::Socket::new(socket, stop),
            Err(error) => last = error,
        }
    }
    Err(last.into())
}
fn discover_with(
    agent: &Agent,
    config: Arc<rustls::ClientConfig>,
    stop: Arc<AtomicBool>,
) -> Result<Work> {
    let mut sock = socket(&agent.connect, stop)?;
    let mut conn = ClientConnection::new(config, agent.server_name.clone().try_into()?)?;
    conn.set_buffer_limit(Some(65536));
    while conn.is_handshaking() {
        conn.complete_io(&mut sock)?;
    }
    if conn.alpn_protocol() != Some(tls::ALPN) {
        return Err("cluster ALPN mismatch".into());
    }
    let mut wire = StreamOwned::new(conn, sock);
    network::write_json(&mut wire, &serde_json::json!({"schema":DISCOVER}))?;
    let work: Work = serde_json::from_slice(&network::read_frame(&mut wire, 65536)?)?;
    if work.schema != DISCOVER {
        return Err("invalid work discovery protocol".into());
    }
    match (&work.job_id, &work.status) {
        (Some(id), Some(status))
            if hex::decode(id)?.len() == 32
                && status["job_id"] == *id
                && status["solution_verified"].is_boolean()
                && status["engine"] == ENGINE => {}
        (None, None) => (),
        _ => return Err("invalid work assignment identity/status".into()),
    }
    Ok(work)
}
pub(super) fn check(agent: &Agent) -> Result<()> {
    let work = discover_with(
        agent,
        tls::client(&agent.tls)?,
        Arc::new(AtomicBool::new(false)),
    )?;
    println!("{}", serde_json::to_string(&work)?);
    Ok(())
}
pub(super) fn check_monitor(monitor: network::InspectArgs) -> Result<()> {
    let agent = Agent {
        connect: monitor.connect,
        server_name: monitor.server_name,
        tls: monitor.tls,
        state_dir: PathBuf::new(),
        devices: vec![0],
        backend: worker::Backend::Cuda,
        seconds: None,
        poll_seconds: 2,
    };
    let work = discover_with(
        &agent,
        tls::client(&agent.tls)?,
        Arc::new(AtomicBool::new(false)),
    )?;
    println!(
        "{}",
        work.status
            .unwrap_or_else(|| serde_json::json!({"active_job":null,"paused":true}))
    );
    Ok(())
}
pub(super) fn offline(path: &Path) -> Result<()> {
    let _lock = runtime::JobLock::acquire(&runtime::sidecar(path, ".coordinator.lock"))?;
    let catalog = load(path)?;
    if let Some(id) = catalog.active {
        let directory = relative(path, catalog.jobs.get(&id).ok_or("active job missing")?);
        let _lock = runtime::JobLock::acquire(&directory.join("coordinator.lock"))?;
        let context = Context::load(&directory)?;
        if context.manifest.job_id != id {
            return Err("catalog/job identity mismatch".into());
        }
        let journal = store::Store::open(&directory.join("points.log"), &context)?;
        println!("{}", journal.status());
    } else {
        println!("{}", serde_json::json!({"active_job":null,"paused":true}));
    }
    Ok(())
}

fn enroll_client(
    address: &str,
    secret: &str,
    keypair: &KeyPair,
    stop: Arc<AtomicBool>,
) -> Result<Credentials> {
    let public = hex::encode(keypair.public_key_raw());
    let (state, message) = Spake2::<Ed25519Group>::start_a(
        &Password::new(secret.as_bytes()),
        &Identity::new(public.as_bytes()),
        &Identity::new(JOIN.as_bytes()),
    );
    let raw = serde_json::to_vec(&Greeting {
        schema: JOIN.into(),
        public_key: public,
        exchange: hex::encode(message),
    })?;
    let mut io = socket(address, stop)?;
    network::write_frame(&mut io, &raw)?;
    let exchange = network::read_frame(&mut io, 64)?;
    if exchange == b"enrollment-busy/v1" {
        return Err(std::io::Error::new(
            std::io::ErrorKind::WouldBlock,
            "coordinator enrollment busy",
        )
        .into());
    }
    validate_exchange(&exchange, b'B')?;
    let key = state
        .finish(&exchange)
        .map_err(|_| "invalid enrollment exchange")?;
    let transcript = transcript(&raw, &exchange);
    verify_tag(
        &key,
        b"server-confirm",
        &transcript,
        &network::read_frame(&mut io, 32)?,
    )?;
    network::write_frame(&mut io, &tag(&key, b"client-confirm", &transcript))?;
    let bytes = network::read_frame(&mut io, 16384)?;
    verify_tag(
        &key,
        b"credentials",
        &bytes,
        &network::read_frame(&mut io, 32)?,
    )?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub(super) fn join(args: Join) -> Result<()> {
    if args.directory.try_exists()? {
        return Err(
            "worker directory already exists; resume with cluster start --config PATH/cluster.json"
                .into(),
        );
    }
    validate_devices(&args.devices)?;
    let secret = password(args.password_file.as_deref())?;
    let keypair = KeyPair::generate_for(&PKCS_ED25519)?;
    let stop = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let credentials = loop {
        match enroll_client(&args.connect, &secret, &keypair, stop.clone()) {
            Ok(credentials) => break credentials,
            Err(error)
                if worker::transient(error.as_ref())
                    && started.elapsed() < Duration::from_secs(60) =>
            {
                eprintln!("Enrollment temporarily unavailable; retrying: {error}");
                let mut jitter = [0];
                getrandom::getrandom(&mut jitter).map_err(|e| e.to_string())?;
                thread::sleep(Duration::from_millis(1000 + u64::from(jitter[0])));
            }
            Err(error) => return Err(error),
        }
    };
    drop(secret);
    let ca = hex::decode(credentials.ca)?;
    let certificate = hex::decode(credentials.certificate)?;
    let key = keypair.serialize_der();
    let agent = Agent {
        connect: credentials.connect,
        server_name: credentials.server_name,
        tls: ".".into(),
        state_dir: "worker-state".into(),
        devices: args.devices,
        backend: args.backend,
        seconds: args.seconds,
        poll_seconds: 2,
    };
    // Verify the issued identity and signed server before publishing any files.
    discover_with(
        &agent,
        tls::client_material(ca.clone(), certificate.clone(), key.clone())?,
        stop,
    )?;
    tls::private_dir(&args.directory)?;
    for (name, bytes) in [
        ("ca.der", ca),
        ("identity.der", certificate),
        ("identity.key", key),
    ] {
        tls::private_file(&args.directory.join(name), &bytes)?;
    }
    let mut local = agent.clone();
    local.tls = args.directory.canonicalize()?;
    local.state_dir = local.tls.join("worker-state");
    tls::private_file(&args.directory.join("START-HERE.txt"), b"ENROLLED WORKER\n\nOpen a terminal in this folder or its original parent.\nWindows: ./ecdlp.exe cluster start\nLinux: ./ecdlp cluster start\nFrom elsewhere add --config PATH/cluster.json.\n\nThe worker checks in automatically and waits for new assignments after a solve.\nUse cluster check for the current assignment; Ctrl+C stops gracefully.\nUse cluster start --replay-only to resend saved pending work without a GPU.\nKeep the identity files, cluster.json and worker-state/ together.\nDo not copy this running identity/state to another machine.\nThe enrollment password is not saved here; rejoining is unnecessary on restart.\nFull guide: https://github.com/jgajek/ecdlp-live/blob/main/docs/cluster.md\n")?;
    profile::write_agent(&args.directory.join("cluster.json"), agent)?;
    println!("Joined. Your password is not saved on this worker. Resume with: ecdlp cluster start --config \"{}\"",args.directory.join("cluster.json").display());
    if !args.no_start {
        run_agent(local, false)?;
    }
    Ok(())
}

struct JobService {
    context: Context,
    store: Mutex<store::Store>,
    leases: Mutex<HashSet<[u8; 16]>>,
    directory: PathBuf,
    _lock: runtime::JobLock,
}
struct Registry {
    catalog: Catalog,
    jobs: BTreeMap<String, Arc<JobService>>,
}
impl Registry {
    fn reload(&mut self, path: &Path) -> Result<()> {
        let next = load(path)?;
        if next.connect != self.catalog.connect
            || next.server_name != self.catalog.server_name
            || next.join_listen != self.catalog.join_listen
            || next.password_file != self.catalog.password_file
        {
            return Err(
                "coordinator connection settings changed; restart before using them".into(),
            );
        }
        if self.jobs.keys().any(|id| !next.jobs.contains_key(id)) {
            return Err("removing retained jobs is not supported while serving".into());
        }
        for (id, directory) in &next.jobs {
            let directory = relative(path, directory).canonicalize()?;
            if let Some(job) = self.jobs.get(id) {
                if job.directory != directory {
                    return Err("retained job directory changed".into());
                }
                continue;
            }
            let lock = runtime::JobLock::acquire(&directory.join("coordinator.lock"))?;
            let context = Context::load(&directory)?;
            if context.manifest.job_id != *id {
                return Err("catalog and prepared job identity disagree".into());
            }
            let store = store::Store::open(&directory.join("points.log"), &context)?;
            store.save_proof(&directory)?;
            self.jobs.insert(
                id.clone(),
                Arc::new(JobService {
                    context,
                    store: Mutex::new(store),
                    leases: Mutex::new(HashSet::new()),
                    directory,
                    _lock: lock,
                }),
            );
        }
        self.catalog = next;
        Ok(())
    }
    fn work(&self) -> Result<Work> {
        let status = if let Some(id) = &self.catalog.active {
            Some(
                self.jobs
                    .get(id)
                    .ok_or("active job not loaded")?
                    .store
                    .lock()
                    .map_err(|_| "job store poisoned")?
                    .status(),
            )
        } else {
            None
        };
        Ok(Work {
            schema: DISCOVER.into(),
            job_id: self.catalog.active.clone(),
            status,
        })
    }
}

pub(super) fn run(args: network::Args) -> Result<()> {
    if !(1..=256).contains(&args.max_connections) || args.max_seconds == Some(0) {
        return Err("invalid coordinator connection or time limit".into());
    }
    let path = args
        .dispatch
        .as_ref()
        .ok_or("catalog path missing")?
        .canonicalize()?;
    let catalog = load(&path)?;
    let _hub_lock = runtime::JobLock::acquire(&runtime::sidecar(&path, ".coordinator.lock"))?;
    let mut registry = Registry {
        catalog: catalog.clone(),
        jobs: BTreeMap::new(),
    };
    registry.reload(&path)?;
    let registry = Mutex::new(registry);
    let config = tls::server(&args.tls)?;
    let listener = TcpListener::bind(args.listen)?;
    listener.set_nonblocking(true)?;
    let enroll_listener = TcpListener::bind(catalog.join_listen)?;
    enroll_listener.set_nonblocking(true)?;
    let ca = args
        .tls
        .parent()
        .ok_or("server identity has no CA parent")?
        .to_owned();
    let stop = network::stop_flag()?;
    let active = AtomicUsize::new(0);
    let started = Instant::now();
    let mut last_join = Instant::now() - Duration::from_secs(1);
    let ready = serde_json::json!({"address":listener.local_addr()?.to_string(),"join_address":enroll_listener.local_addr()?.to_string(),"job_id":Context::load(&args.directory)?.manifest.job_id,"mutual_tls":true});
    runtime::atomic_json(&args.directory.join("server-ready.json"), &ready)?;
    println!("{ready}");
    std::io::stdout().flush()?;
    let result = thread::scope(|scope| -> Result<()> {
        while !stop.load(Ordering::Relaxed)
            && !args
                .max_seconds
                .is_some_and(|s| started.elapsed() >= Duration::from_secs(s))
            && !args.stop_file.as_ref().is_some_and(|p| p.exists())
        {
            for enrollment in [false, true] {
                let accepted = if enrollment {
                    enroll_listener.accept()
                } else {
                    listener.accept()
                };
                match accepted {
                    Ok((mut socket, _)) => {
                        if active.load(Ordering::Relaxed) >= args.max_connections as usize
                            || (enrollment && last_join.elapsed() < Duration::from_secs(1))
                        {
                            if enrollment
                                && socket
                                    .set_write_timeout(Some(Duration::from_millis(100)))
                                    .is_ok()
                            {
                                let _ = network::write_frame(&mut socket, b"enrollment-busy/v1");
                            }
                            drop(socket);
                            continue;
                        }
                        if enrollment {
                            last_join = Instant::now();
                        }
                        active.fetch_add(1, Ordering::Relaxed);
                        let (active, registry, path, ca) = (&active, &registry, &path, &ca);
                        let (stop, config, catalog) =
                            (stop.clone(), config.clone(), catalog.clone());
                        scope.spawn(move || {
                            struct Active<'a>(&'a AtomicUsize);
                            impl Drop for Active<'_> {
                                fn drop(&mut self) {
                                    self.0.fetch_sub(1, Ordering::Relaxed);
                                }
                            }
                            let _active = Active(active);
                            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                                || -> Result<()> {
                                    if enrollment {
                                        return enroll(socket, &catalog, path, ca, stop.clone());
                                    }
                                    let (mut wire, certificate) =
                                        network::accept(socket, config, stop.clone())?;
                                    wire.sock.arm(10);
                                    let raw = network::read_frame(&mut wire, 4096)?;
                                    let value: serde_json::Value = serde_json::from_slice(&raw)?;
                                    if value["schema"] == DISCOVER {
                                        if value.as_object().map(|o| o.len()) != Some(1) {
                                            return Err("invalid work check-in".into());
                                        }
                                        let work = {
                                            let mut registry =
                                                registry.lock().map_err(|_| "catalog poisoned")?;
                                            registry.reload(path)?;
                                            registry.work()?
                                        };
                                        return network::write_json(&mut wire, &work);
                                    }
                                    let hello: network::Hello = serde_json::from_value(value)?;
                                    let job = registry
                                        .lock()
                                        .map_err(|_| "catalog poisoned")?
                                        .jobs
                                        .get(&hello.job_id)
                                        .cloned()
                                        .ok_or("job not retained by this coordinator")?;
                                    network::session(
                                        wire,
                                        certificate,
                                        hello,
                                        &job.context,
                                        &job.store,
                                        &job.leases,
                                        &job.directory,
                                        stop.clone(),
                                    )
                                },
                            ));
                            match result {
                                Ok(Err(error)) => eprintln!("Cluster connection closed: {error}"),
                                Err(_) => {
                                    stop.store(true, Ordering::Relaxed);
                                    eprintln!("Cluster handler panicked; stopping for recovery");
                                }
                                _ => (),
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                    Err(e) => {
                        stop.store(true, Ordering::Relaxed);
                        return Err(e.into());
                    }
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        stop.store(true, Ordering::Relaxed);
        Ok(())
    });
    let registry = registry.into_inner().map_err(|_| "catalog poisoned")?;
    for job in registry.jobs.values() {
        let store = job.store.lock().map_err(|_| "job store poisoned")?;
        store.save_proof(&job.directory)?;
        runtime::atomic_json(&job.directory.join("server-status.json"), &store.status())?;
    }
    result
}

fn validate_devices(devices: &[usize]) -> Result<()> {
    let mut unique = HashSet::new();
    if devices.is_empty() || devices.len() > 16 || devices.iter().any(|d| !unique.insert(d)) {
        return Err("choose 1–16 distinct device indices".into());
    }
    Ok(())
}
fn worker_args(agent: &Agent, id: &str, replay: bool) -> worker::Args {
    worker::Args {
        connect: agent.connect.clone(),
        server_name: agent.server_name.clone(),
        tls: agent.tls.clone(),
        job_id: id.into(),
        state_dir: agent.state_dir.clone(),
        devices: agent.devices.clone(),
        backend: agent.backend,
        gpu_threads: 32768,
        seconds: if replay { 10 } else { 86400 },
        flush_ms: 100,
        replay_only: replay,
    }
}
fn wait(stop: &AtomicBool, duration: Duration) {
    let start = Instant::now();
    while !stop.load(Ordering::Relaxed) && start.elapsed() < duration {
        thread::sleep(Duration::from_millis(50));
    }
}
pub(super) fn run_agent(agent: Agent, replay_only: bool) -> Result<()> {
    validate_devices(&agent.devices)?;
    if !(1..=300).contains(&agent.poll_seconds) || agent.seconds == Some(0) {
        return Err("invalid agent polling/runtime limit".into());
    }
    fs::create_dir_all(&agent.state_dir)?;
    let _lock = runtime::JobLock::acquire(&agent.state_dir.join("agent.lock"))?;
    let config = tls::client(&agent.tls)?;
    let stop = network::stop_flag()?;
    let start = Instant::now();
    let expired = || {
        agent
            .seconds
            .is_some_and(|s| start.elapsed() >= Duration::from_secs(s))
    };
    // Replay every saved job before taking a new assignment. Retained catalogs
    // let an old pending batch be acknowledged after a daily job has changed.
    let replay = |stop: Arc<AtomicBool>| -> Result<()> {
        for entry in fs::read_dir(&agent.state_dir)? {
            let entry = entry?;
            let id = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_dir() && id.len() == 64 && hex::decode(&id).is_ok() {
                // Replay saved streams even when the selected GPUs changed or
                // the old device is no longer installed. Replay needs no GPU.
                let mut devices = Vec::new();
                for device in fs::read_dir(entry.path())? {
                    let device = device?;
                    if !device.file_type()?.is_dir()
                        || !device.path().join("state.json").try_exists()?
                    {
                        continue;
                    }
                    let name = device.file_name();
                    let name = name.to_string_lossy();
                    if let Some(index) = name
                        .strip_prefix("device-")
                        .and_then(|s| s.parse::<usize>().ok())
                    {
                        devices.push(index);
                    }
                }
                devices.sort_unstable();
                devices.dedup();
                for devices in devices.chunks(16) {
                    let mut args = worker_args(&agent, &id, true);
                    args.devices = devices.to_vec();
                    worker::run_with_stop(args, stop.clone())?;
                }
            }
        }
        Ok(())
    };
    replay(stop.clone())?;
    if replay_only {
        return Ok(());
    }
    if matches!(agent.backend, worker::Backend::Cuda) && !stop.load(Ordering::Relaxed) && !expired()
    {
        crate::require_cuda()?;
        #[cfg(feature = "cuda")]
        crate::cuda::prewarm(&agent.devices)?;
    }
    while !stop.load(Ordering::Relaxed) && !expired() {
        let work = match discover_with(&agent, config.clone(), stop.clone()) {
            Ok(work) => work,
            Err(error) if worker::transient(error.as_ref()) => {
                eprintln!("Coordinator unavailable; checking again: {error}");
                wait(&stop, Duration::from_secs(agent.poll_seconds));
                continue;
            }
            Err(error) => return Err(error),
        };
        let Some(id) = work.job_id.filter(|_| {
            work.status
                .as_ref()
                .is_some_and(|s| s["solution_verified"] == false)
        }) else {
            wait(&stop, Duration::from_secs(agent.poll_seconds));
            continue;
        };
        println!(
            "Assigned job {id}; checking in every {} seconds",
            agent.poll_seconds
        );
        let job_stop = Arc::new(AtomicBool::new(false));
        let done = AtomicBool::new(false);
        let result = thread::scope(|scope| {
            let (agent, config, stop, job_stop, id, done) = (
                &agent,
                config.clone(),
                stop.clone(),
                job_stop.clone(),
                &id,
                &done,
            );
            let run_stop = job_stop.clone();
            let monitor = scope.spawn(move || {
                let mut last = Instant::now();
                while !done.load(Ordering::Relaxed) {
                    if stop.load(Ordering::Relaxed)
                        || agent
                            .seconds
                            .is_some_and(|s| start.elapsed() >= Duration::from_secs(s))
                    {
                        job_stop.store(true, Ordering::Relaxed);
                        break;
                    }
                    if last.elapsed() >= Duration::from_secs(agent.poll_seconds) {
                        match discover_with(agent, config.clone(), stop.clone()) {
                            Ok(work)
                                if work.job_id.as_ref() != Some(id)
                                    || work
                                        .status
                                        .as_ref()
                                        .is_some_and(|s| s["solution_verified"] == true) =>
                            {
                                job_stop.store(true, Ordering::Relaxed);
                                break;
                            }
                            Ok(_) => (),
                            Err(error) if worker::transient(error.as_ref()) => eprintln!(
                                "Work check-in interrupted; retaining current job: {error}"
                            ),
                            Err(error) => {
                                job_stop.store(true, Ordering::Relaxed);
                                return Some(error.to_string());
                            }
                        }
                        last = Instant::now();
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                None
            });
            let result = worker::run_with_stop(worker_args(agent, id, false), run_stop);
            done.store(true, Ordering::Relaxed);
            match monitor.join() {
                Ok(Some(error)) => Err(format!("work check-in failed: {error}").into()),
                Err(_) => Err("work check-in monitor panicked".into()),
                Ok(None) => result,
            }
        });
        result?;
        if !stop.load(Ordering::Relaxed) && !expired() {
            replay(stop.clone())?;
        }
    }
    println!("Worker stopped; saved identity and pending work retained");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn enrollment_rejects_torsion_identity_reflection_and_noncanonical_points() {
        use curve25519_dalek::constants::{ED25519_BASEPOINT_POINT, EIGHT_TORSION};
        for point in EIGHT_TORSION {
            for value in [point, point + ED25519_BASEPOINT_POINT] {
                let mut bytes = vec![b'A'];
                bytes.extend(value.compress().as_bytes());
                assert_eq!(
                    validate_exchange(&bytes, b'A').is_ok(),
                    value == ED25519_BASEPOINT_POINT
                );
            }
        }
        for message in [vec![], vec![b'A'; 32], vec![b'A'; 34]] {
            assert!(validate_exchange(&message, b'A').is_err());
        }
        let (a, msg_a) = Spake2::<Ed25519Group>::start_a(
            &Password::new(b"password"),
            &Identity::new(b"worker"),
            &Identity::new(JOIN.as_bytes()),
        );
        let (b, msg_b) = Spake2::<Ed25519Group>::start_b(
            &Password::new(b"password"),
            &Identity::new(b"worker"),
            &Identity::new(JOIN.as_bytes()),
        );
        validate_exchange(&msg_a, b'A').unwrap();
        validate_exchange(&msg_b, b'B').unwrap();
        assert!(validate_exchange(&msg_a, b'B').is_err());
        assert!(validate_exchange(&msg_b, b'A').is_err());
        let key_a = a.finish(&msg_b).unwrap();
        let key_b = b.finish(&msg_a).unwrap();
        assert_eq!(key_a, key_b);
        let tag = tag(&key_a, b"server-confirm", b"transcript");
        verify_tag(&key_b, b"server-confirm", b"transcript", &tag).unwrap();
        assert!(verify_tag(&key_b, b"client-confirm", b"transcript", &tag).is_err());
        assert!(verify_tag(&key_b, b"server-confirm", b"changed transcript", &tag).is_err());
        // y = p+1 is a noncanonical encoding of a small-order point.
        let mut bytes = vec![b'A'];
        bytes.extend([0xee]);
        bytes.extend([0xff; 30]);
        bytes.push(0x7f);
        assert!(validate_exchange(&bytes, b'A').is_err());
    }
}
