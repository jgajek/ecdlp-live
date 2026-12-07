//! Bounded TLS framing and a shared, durable coordinator.
use super::*;
use clap::Args as ClapArgs;
use rustls::{pki_types::ServerName, ClientConnection, ServerConnection, StreamOwned};
use std::{
    collections::HashSet,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

const WIRE: &str = "ecdlp-participant/cluster-wire/v1";
#[derive(ClapArgs, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Args {
    /// Optional password enrollment and assignment catalog
    #[arg(long)]
    #[serde(default)]
    pub(super) dispatch: Option<PathBuf>,
    #[arg(long)]
    pub(super) directory: PathBuf,
    /// Directory containing ca.der, identity.der and identity.key
    #[arg(long)]
    pub(super) tls: PathBuf,
    #[arg(long, default_value = "127.0.0.1:7638")]
    pub(super) listen: SocketAddr,
    #[arg(long,value_parser=clap::value_parser!(u64).range(1..))]
    pub(super) max_seconds: Option<u64>,
    #[arg(long)]
    pub(super) stop_file: Option<PathBuf>,
    #[arg(long,default_value_t=64,value_parser=clap::value_parser!(u16).range(1..=256))]
    pub(super) max_connections: u16,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Hello {
    pub(super) schema: String,
    pub(super) job_id: String,
    pub(super) stream: String,
}
#[derive(ClapArgs, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectArgs {
    #[arg(long)]
    pub(super) connect: String,
    #[arg(long)]
    pub(super) server_name: String,
    #[arg(long)]
    pub(super) tls: PathBuf,
    #[arg(long)]
    pub(super) job_id: String,
}
pub fn inspect(args: InspectArgs) -> Result<()> {
    let job = hex::decode(&args.job_id)?
        .try_into()
        .map_err(|_| "job ID must be 32-byte hex")?;
    let mut stream = [0; 16];
    getrandom::getrandom(&mut stream).map_err(|e| e.to_string())?;
    let client = Client::connect(
        &args.connect,
        &args.server_name,
        tls::client(&args.tls)?,
        &job,
        &stream,
        Arc::new(AtomicBool::new(false)),
    )?;
    println!("{}", client.status);
    Ok(())
}

pub fn stop_flag() -> Result<Arc<AtomicBool>> {
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
    Ok(stop)
}
pub fn read_frame(io: &mut impl Read, max: usize) -> Result<Vec<u8>> {
    let mut size = [0; 4];
    io.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if size == 0 || size > max {
        return Err("cluster frame exceeds its size bound".into());
    }
    let mut raw = vec![0; size];
    io.read_exact(&mut raw)?;
    Ok(raw)
}
pub fn write_frame(io: &mut impl Write, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() || bytes.len() > store::MAX_BATCH_BYTES {
        return Err("invalid outbound cluster frame size".into());
    }
    io.write_all(&(bytes.len() as u32).to_le_bytes())?;
    io.write_all(bytes)?;
    io.flush()?;
    Ok(())
}
pub(super) fn write_json(io: &mut impl Write, value: &impl Serialize) -> Result<()> {
    write_frame(io, &serde_json::to_vec(value)?)
}
pub fn worker_id(certificate: &[u8], stream: &[u8; 16]) -> [u8; 16] {
    let mut hash = Sha256::new();
    hash.update(b"ecdlp-worker/v1");
    hash.update(certificate);
    hash.update(stream);
    hash.finalize()[..16].try_into().unwrap()
}
pub fn batch_digest(job: &[u8; 32], raw: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(job);
    hash.update(raw);
    hex::encode(hash.finalize())
}
struct Active<'a>(&'a AtomicUsize);
impl Drop for Active<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}
struct Lease<'a> {
    ids: &'a Mutex<HashSet<[u8; 16]>>,
    id: [u8; 16],
}
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        if let Ok(mut ids) = self.ids.lock() {
            ids.remove(&self.id);
        }
    }
}

fn connection(
    socket: TcpStream,
    config: Arc<rustls::ServerConfig>,
    context: &Context,
    store: &Mutex<store::Store>,
    leases: &Mutex<HashSet<[u8; 16]>>,
    directory: &Path,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    let (mut wire, certificate) = accept(socket, config, stop.clone())?;
    wire.sock.arm(10);
    let hello: Hello = serde_json::from_slice(&read_frame(&mut wire, 4096)?)?;
    session(
        wire,
        certificate,
        hello,
        context,
        store,
        leases,
        directory,
        stop,
    )
}

pub(super) fn accept(
    socket: TcpStream,
    config: Arc<rustls::ServerConfig>,
    stop: Arc<AtomicBool>,
) -> Result<(StreamOwned<ServerConnection, tls::Socket>, Vec<u8>)> {
    let mut conn = ServerConnection::new(config)?;
    conn.set_buffer_limit(Some(65536));
    let mut io = tls::Socket::new(socket, stop.clone())?;
    while conn.is_handshaking() {
        conn.complete_io(&mut io)?;
    }
    if conn.alpn_protocol() != Some(tls::ALPN) {
        return Err("cluster ALPN mismatch".into());
    }
    let certificate = conn
        .peer_certificates()
        .and_then(|c| c.first())
        .ok_or("worker certificate missing")?
        .as_ref()
        .to_vec();
    Ok((StreamOwned::new(conn, io), certificate))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn session(
    mut wire: StreamOwned<ServerConnection, tls::Socket>,
    certificate: Vec<u8>,
    hello: Hello,
    context: &Context,
    store: &Mutex<store::Store>,
    leases: &Mutex<HashSet<[u8; 16]>>,
    directory: &Path,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    if hello.schema != WIRE || hello.job_id != hex::encode(context.id) {
        write_json(
            &mut wire,
            &serde_json::json!({"ok":false,"error":"greeting/job mismatch"}),
        )?;
        return Err("cluster greeting/job mismatch".into());
    }
    let stream: [u8; 16] = hex::decode(&hello.stream)?
        .try_into()
        .map_err(|_| "invalid worker stream identity")?;
    if stream == [0; 16] {
        return Err("worker stream identity is zero".into());
    }
    let id = worker_id(&certificate, &stream);
    if !leases
        .lock()
        .map_err(|_| "worker lease lock poisoned")?
        .insert(id)
    {
        write_json(
            &mut wire,
            &serde_json::json!({"ok":false,"error":"stream-busy"}),
        )?;
        return Err("worker stream already connected".into());
    }
    let _lease = Lease { ids: leases, id };
    let (last, solved, status) = {
        let store = store.lock().map_err(|_| "coordinator lock poisoned")?;
        (store.last_sequence(&id), store.solved(), store.status())
    };
    write_json(
        &mut wire,
        &serde_json::json!({"ok":true,"schema":WIRE,"manifest":context.manifest,
        "worker":hex::encode(id),"last_sequence":last,"solution_verified":solved,"status":status}),
    )?;
    while !stop.load(Ordering::Relaxed) {
        wire.sock.arm(60);
        let raw = read_frame(&mut wire, store::MAX_BATCH_BYTES)?;
        let batch = store::Batch::decode(&raw)?;
        if batch.worker != id {
            return Err("batch identity does not match TLS certificate/stream".into());
        }
        let response = {
            let mut store = store.lock().map_err(|_| "coordinator lock poisoned")?;
            match store.ingest(&raw) {
                Ok(mut ack) => {
                    ack["ok"] = true.into();
                    ack["solution_verified"] = store.solved().into();
                    if let Err(error) = store.save_proof(directory) {
                        eprintln!("Verified solution is in the durable journal; proof save failed: {error}");
                    }
                    ack
                }
                Err(error) => serde_json::json!({"ok":false,"error":error.to_string()}),
            }
        };
        wire.sock.arm(10);
        write_json(&mut wire, &response)?;
        if response["ok"] != true || response["solution_verified"] == true {
            break;
        }
    }
    wire.conn.send_close_notify();
    let _ = wire.flush();
    Ok(())
}
pub fn run(args: Args) -> Result<()> {
    if args.dispatch.is_some() {
        return super::hub::run(args);
    }
    if !(1..=256).contains(&args.max_connections) || args.max_seconds == Some(0) {
        return Err("invalid coordinator connection or time limit".into());
    }
    let _lock = runtime::JobLock::acquire(&args.directory.join("coordinator.lock"))?;
    let context = Context::load(&args.directory)?;
    let config = tls::server(&args.tls)?;
    let journal = store::Store::open(&args.directory.join("points.log"), &context)?;
    journal.save_proof(&args.directory)?;
    let store = Mutex::new(journal);
    let listener = TcpListener::bind(args.listen)?;
    listener.set_nonblocking(true)?;
    let stop = stop_flag()?;
    let active = AtomicUsize::new(0);
    let leases = Mutex::new(HashSet::new());
    let ready = serde_json::json!({"address":listener.local_addr()?.to_string(),"job_id":hex::encode(context.id),"mutual_tls":true});
    runtime::atomic_json(&args.directory.join("server-ready.json"), &ready)?;
    println!("{ready}");
    std::io::stdout().flush()?;
    let started = Instant::now();
    let result = thread::scope(|scope| -> Result<()> {
        while !stop.load(Ordering::Relaxed) {
            if args
                .max_seconds
                .is_some_and(|s| started.elapsed() >= Duration::from_secs(s))
                || args.stop_file.as_ref().is_some_and(|p| p.exists())
            {
                break;
            }
            match listener.accept() {
                Ok((socket, _)) => {
                    if active.load(Ordering::Relaxed) >= args.max_connections as usize {
                        drop(socket);
                        continue;
                    }
                    active.fetch_add(1, Ordering::Relaxed);
                    let (context, store, leases, active, directory) =
                        (&context, &store, &leases, &active, &args.directory);
                    let config = config.clone();
                    let stop = stop.clone();
                    scope.spawn(move || {
                        let _active = Active(active);
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            connection(
                                socket,
                                config,
                                context,
                                store,
                                leases,
                                directory,
                                stop.clone(),
                            )
                        })) {
                            Ok(Err(error)) => eprintln!("Cluster connection closed: {error}"),
                            Err(_) => {
                                stop.store(true, Ordering::Relaxed);
                                eprintln!(
                                    "Cluster handler panicked; stopping for journal recovery"
                                );
                            }
                            Ok(Ok(())) => (),
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(e) => {
                    stop.store(true, Ordering::Relaxed);
                    return Err(e.into());
                }
            }
        }
        stop.store(true, Ordering::Relaxed);
        Ok(())
    });
    let journal = store
        .into_inner()
        .map_err(|_| "coordinator lock poisoned")?;
    journal.save_proof(&args.directory)?;
    runtime::atomic_json(
        &args.directory.join("server-status.json"),
        &journal.status(),
    )?;
    result
}

pub struct Client {
    pub wire: StreamOwned<ClientConnection, tls::Socket>,
    pub context: Context,
    pub worker: [u8; 16],
    pub last: u64,
    pub solved: bool,
    pub status: serde_json::Value,
}
impl Client {
    pub fn connect(
        address: &str,
        server_name: &str,
        config: Arc<rustls::ClientConfig>,
        expected_job: &[u8; 32],
        stream: &[u8; 16],
        stop: Arc<AtomicBool>,
    ) -> Result<Self> {
        use std::net::ToSocketAddrs;
        let addresses = address.to_socket_addrs()?;
        let mut socket = None;
        let mut last = std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "no coordinator addresses connected",
        );
        for address in addresses.take(8) {
            if stop.load(Ordering::Relaxed) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::ConnectionAborted,
                    "worker stopping",
                )
                .into());
            }
            match TcpStream::connect_timeout(&address, Duration::from_secs(3)) {
                Ok(s) => {
                    socket = Some(s);
                    break;
                }
                Err(error) => last = error,
            }
        }
        let socket = socket.ok_or(last)?;
        let mut conn =
            ClientConnection::new(config, ServerName::try_from(server_name.to_owned())?)?;
        conn.set_buffer_limit(Some(65536));
        let mut io = tls::Socket::new(socket, stop)?;
        while conn.is_handshaking() {
            conn.complete_io(&mut io)?;
        }
        if conn.alpn_protocol() != Some(tls::ALPN) {
            return Err("cluster ALPN mismatch".into());
        }
        let mut wire = StreamOwned::new(conn, io);
        write_json(
            &mut wire,
            &Hello {
                schema: WIRE.into(),
                job_id: hex::encode(expected_job),
                stream: hex::encode(stream),
            },
        )?;
        let welcome: serde_json::Value = serde_json::from_slice(&read_frame(&mut wire, 65536)?)?;
        if welcome["ok"] != true && welcome["error"] == "stream-busy" {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "previous worker connection is still closing",
            )
            .into());
        }
        if welcome["ok"] != true || welcome["schema"] != WIRE {
            return Err("invalid coordinator greeting".into());
        }
        let context = Context::from_manifest(serde_json::from_value(welcome["manifest"].clone())?)?;
        if context.id != *expected_job {
            return Err("coordinator returned a different job".into());
        }
        if welcome["status"]["job_id"] != hex::encode(expected_job)
            || welcome["status"]["curve"] != context.manifest.job.curve
            || welcome["status"]["engine"] != ENGINE
            || welcome["status"]["solution_verified"] != welcome["solution_verified"]
        {
            return Err("coordinator status does not match the verified job".into());
        }
        Ok(Self {
            worker: hex::decode(
                welcome["worker"]
                    .as_str()
                    .ok_or("missing worker identity")?,
            )?
            .try_into()
            .map_err(|_| "bad worker identity")?,
            last: welcome["last_sequence"]
                .as_u64()
                .ok_or("missing worker sequence")?,
            solved: welcome["solution_verified"]
                .as_bool()
                .ok_or("missing solution status")?,
            context,
            wire,
            status: welcome["status"].clone(),
        })
    }
    pub fn send(&mut self, raw: &[u8]) -> Result<serde_json::Value> {
        self.wire.sock.arm(10);
        write_frame(&mut self.wire, raw)?;
        let ack: serde_json::Value = serde_json::from_slice(&read_frame(&mut self.wire, 65536)?)?;
        Ok(ack)
    }
}
