//! Portable launch profiles wrap the same durable coordinator/worker engines.
use super::*;
use clap::Args;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

const PROFILE: &str = "ecdlp-participant/cluster-profile/v1";

#[derive(Args)]
pub struct Init {
    /// Address workers use to reach this machine; also pins the TLS server name
    #[arg(long)]
    host: String,
    #[arg(long, value_parser = crate::parse_handle)]
    handle: String,
    #[arg(long, default_value = "ecdlp-80", value_parser = crate::parse_curve)]
    curve: String,
    /// Give each machine its own identity (comma-separated names)
    #[arg(long, value_delimiter = ',', default_value = "worker1")]
    workers: Vec<String>,
    #[arg(long, default_value = "cluster")]
    directory: PathBuf,
    #[arg(long, default_value_t = 7638, value_parser = clap::value_parser!(u16).range(1..))]
    port: u16,
    /// Password enrollment port; defaults to the work port plus one
    #[arg(long, value_parser=clap::value_parser!(u16).range(1..))]
    join_port: Option<u16>,
    /// Use this password file; otherwise generate a strong random password
    #[arg(long)]
    password_file: Option<PathBuf>,
    #[arg(long, default_value = "0.0.0.0")]
    listen_ip: IpAddr,
    #[arg(long)]
    date: Option<String>,
    #[arg(long)]
    beacon: Option<PathBuf>,
    /// Defaults to the selected curve's GPU recommendation
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=30))]
    dp_bits: Option<u32>,
    #[arg(long, default_value_t = 1000000, value_parser = clap::value_parser!(u64).range(1..=1000000000))]
    max_points: u64,
    #[arg(long, default_value_t = 1073741824, value_parser = clap::value_parser!(u64).range(1024..=1099511627776))]
    max_journal_bytes: u64,
}

#[derive(Args)]
pub struct Start {
    /// Saved profile; otherwise find cluster.json, cluster/cluster.json or worker/cluster.json
    #[arg(long)]
    config: Option<PathBuf>,
    /// Override a worker's GPU selection for this run
    #[arg(long, value_delimiter = ',')]
    devices: Option<Vec<usize>>,
    /// Worker search budget or coordinator runtime, in seconds
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    seconds: Option<u64>,
    /// Worker-only diagnostic backend; cuda is the saved default
    #[arg(long, value_enum)]
    backend: Option<worker::Backend>,
    /// Worker-only: resend its saved pending batch without starting a GPU
    #[arg(long)]
    replay_only: bool,
}

#[derive(Args)]
pub struct Check {
    /// Saved profile; otherwise find cluster.json, cluster/cluster.json or worker/cluster.json
    #[arg(long)]
    config: Option<PathBuf>,
    /// Coordinator only: inspect/recover its journal while it is stopped
    #[arg(long)]
    offline: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    schema: String,
    settings: Settings,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "kebab-case", deny_unknown_fields)]
enum Settings {
    Coordinator {
        server: network::Args,
        monitor: network::InspectArgs,
    },
    Worker {
        worker: worker::Args,
    },
    Agent {
        agent: hub::Agent,
    },
}

pub(super) fn write_agent(path: &Path, agent: hub::Agent) -> Result<()> {
    write(path, Settings::Agent { agent })
}

pub(super) fn catalog_path(config: Option<PathBuf>) -> Result<PathBuf> {
    match load(&config_path(config)?)? {
        Settings::Coordinator { server, .. } => server.dispatch.ok_or_else(|| {
            "this coordinator has no password/assignment catalog; create a new cluster".into()
        }),
        _ => Err("assign requires a coordinator profile".into()),
    }
}

fn write(path: &Path, settings: Settings) -> Result<()> {
    crate::save_new(
        path,
        &Profile {
            schema: PROFILE.into(),
            settings,
        },
    )
}

fn resolve(base: &Path, path: &mut PathBuf) {
    if path.is_relative() {
        *path = base.join(&*path);
    }
}

fn config_path(explicit: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = explicit {
        return Ok(path);
    }
    let mut found = Vec::new();
    for name in [
        "cluster.json",
        "cluster/cluster.json",
        "worker/cluster.json",
    ] {
        let path = PathBuf::from(name);
        if path.try_exists()? {
            found.push(path);
        }
    }
    match found.len() {
        0=>Err("No cluster profile found. Create a coordinator with cluster init, join as a worker with cluster join --connect HOST:7639, or use --config PATH".into()),
        1=>Ok(found.remove(0)),
        _=>Err("Multiple cluster profiles found; select the intended cluster with --config PATH".into()),
    }
}

fn instructions(path: &Path, text: &str) -> Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    runtime::sync_parent(path)
}

fn load(path: &Path) -> Result<Settings> {
    let path = path.canonicalize()?;
    let base = path.parent().ok_or("profile has no parent directory")?;
    let profile: Profile = serde_json::from_str(&read_bounded(&path)?)?;
    if profile.schema != PROFILE {
        return Err("unsupported cluster profile version".into());
    }
    let mut settings = profile.settings;
    match &mut settings {
        Settings::Coordinator { server, monitor } => {
            resolve(base, &mut server.directory);
            resolve(base, &mut server.tls);
            if let Some(path) = &mut server.dispatch {
                resolve(base, path);
            }
            if let Some(path) = &mut server.stop_file {
                resolve(base, path);
            }
            resolve(base, &mut monitor.tls);
            // Refuse a swapped job directory before starting the listener.
            if Context::load(&server.directory)?.manifest.job_id != monitor.job_id {
                return Err("coordinator profile and job identity disagree".into());
            }
        }
        Settings::Worker { worker } => {
            resolve(base, &mut worker.tls);
            resolve(base, &mut worker.state_dir);
        }
        Settings::Agent { agent } => {
            resolve(base, &mut agent.tls);
            resolve(base, &mut agent.state_dir);
        }
    }
    Ok(settings)
}

pub fn init(args: Init) -> Result<()> {
    if let Some(path) = &args.password_file {
        hub::validate_password_file(path)?;
    }
    let join_port = args
        .join_port
        .or_else(|| args.port.checked_add(1))
        .ok_or("set --join-port when the work port is 65535")?;
    if join_port == args.port {
        return Err("work and enrollment ports must differ".into());
    }
    tls::validate_names(&args.host, &args.workers)?;
    if args
        .host
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_unspecified())
    {
        return Err(
            "--host must be an address workers can reach, not an unspecified bind address".into(),
        );
    }
    let curve = CurveId::from_str(&args.curve).ok_or("unknown cluster curve")?;
    Reference::new(curve)?;
    if args.directory.try_exists()? {
        return Err("cluster directory already exists; resume with cluster start --config PATH/cluster.json, or choose a fresh --directory".into());
    }
    // Network and mathematical validation finish before creating any output.
    let context = prepare(Preparation {
        curve: args.curve,
        handle: args.handle,
        date: args.date,
        beacon: args.beacon,
        dp_bits: args.dp_bits.unwrap_or_else(|| default_dp(curve)),
        max_points: args.max_points,
        max_journal_bytes: args.max_journal_bytes,
    })?;
    // create_dir still prevents overwrites if another setup wins the race.
    tls::private_dir(&args.directory)?;
    let result = (|| -> Result<()> {
        initialize(&args.directory.join("job"), &context)?;
        tls::init(&args.directory.join("tls"), &args.host, &args.workers)?;
        hub::initialize(
            &args.directory,
            &context,
            match args.host.parse::<IpAddr>() {
                Ok(ip) => SocketAddr::new(ip, args.port).to_string(),
                Err(_) => format!("{}:{}", args.host, args.port),
            },
            args.host.clone(),
            SocketAddr::new(args.listen_ip, join_port),
            args.password_file.as_deref(),
        )?;
        tls::private_dir(&args.directory.join("workers"))?;
        let connect = match args.host.parse::<IpAddr>() {
            Ok(ip) => SocketAddr::new(ip, args.port).to_string(),
            Err(_) => format!("{}:{}", args.host, args.port),
        };
        for name in &args.workers {
            let folder = args.directory.join("workers").join(name);
            fs::rename(args.directory.join("tls").join(name), &folder)?;
            runtime::sync_parent(&folder)?;
            write(
                &folder.join("cluster.json"),
                Settings::Worker {
                    worker: worker::Args {
                        connect: connect.clone(),
                        server_name: args.host.clone(),
                        tls: ".".into(),
                        job_id: context.manifest.job_id.clone(),
                        state_dir: "worker-state".into(),
                        devices: vec![0],
                        backend: worker::Backend::Cuda,
                        gpu_threads: 32768,
                        seconds: 86400,
                        flush_ms: 100,
                        replay_only: false,
                    },
                },
            )?;
            instructions(
                &folder.join("START-HERE.txt"),
                r#"WORKER

Use the same development version as the coordinator. Put the CUDA-enabled
ecdlp executable in this folder and open a terminal here.

Windows PowerShell:
  ./ecdlp.exe cuda-check --device 0
  ./ecdlp.exe cluster start

Linux: use ./ecdlp instead. For multiple GPUs add --devices 0,1.
In another terminal: ./ecdlp.exe cluster check

Stop with Ctrl+C. Resume with the same start command. Temporary network
failures reconnect automatically. Keep cluster.json, credentials and worker-state/
together. Do not copy an active worker's state to another running machine.
To resend only saved pending work: ./ecdlp.exe cluster start --replay-only

This folder contains private credentials: give it only to its assigned worker.
The coordinator must be running and reachable before starting workers.
Nothing is submitted automatically. Full guide: https://github.com/jgajek/ecdlp-live/blob/main/docs/cluster.md
"#,
            )?;
        }
        instructions(
            &args.directory.join("START-HERE.txt"),
            r#"COORDINATOR

Put ecdlp in this folder (a CPU build is sufficient) and open a terminal here.
Windows PowerShell: ./ecdlp.exe cluster start
Linux/macOS: ./ecdlp cluster start
You can also run from the parent of the default cluster/ folder.

Workers download the CUDA client and run cluster join --connect HOST:7639
(substitute your reachable host and chosen enrollment port). Share the password
in join-password.txt privately; the client prompts for it. Workers then keep
checking in for assignments. Allow the work and enrollment TCP ports (7638 and
7639 by default) on the intended network. Keep tls/ and join-password.txt private.
The workers/NAME folders are optional manual profiles pinned to the initial job.

In another terminal: ./ecdlp.exe cluster check
Stop with Ctrl+C; resume with the same start command, without running init again.
When stopped: ./ecdlp.exe cluster check --offline
Offline inspection holds the job lock and can repair an incomplete final append;
it refuses access while the coordinator is running. Keep job/ with its journal.

A verified initial solution is saved as job/proof.json. Later proofs are saved
under jobs/JOB_ID/. Verify and submit explicitly. To assign today's new puzzle:
  ./ecdlp.exe cluster assign --curve ecdlp-64
To pause assignments: ./ecdlp.exe cluster assign --pause
To resume an existing job: ./ecdlp.exe cluster assign --job PATH
Each job stays on its original UTC day; assignments change only when requested.
Full guide: https://github.com/jgajek/ecdlp-live/blob/main/docs/cluster.md
"#,
        )?;
        // Publish the coordinator launch profile last: incomplete setup is not runnable.
        write(
            &args.directory.join("cluster.json"),
            Settings::Coordinator {
                server: network::Args {
                    dispatch: Some("catalog.json".into()),
                    directory: "job".into(),
                    tls: "tls/server".into(),
                    listen: SocketAddr::new(args.listen_ip, args.port),
                    max_seconds: None,
                    stop_file: None,
                    max_connections: 64,
                },
                monitor: network::InspectArgs {
                    connect: SocketAddr::new(
                        if args.listen_ip.is_unspecified() {
                            if args.listen_ip.is_ipv4() {
                                IpAddr::V4(Ipv4Addr::LOCALHOST)
                            } else {
                                IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)
                            }
                        } else {
                            args.listen_ip
                        },
                        args.port,
                    )
                    .to_string(),
                    server_name: args.host.clone(),
                    tls: PathBuf::from("workers").join(&args.workers[0]),
                    job_id: context.manifest.job_id,
                },
            },
        )?;
        Ok(())
    })();
    if let Err(error) = result {
        return Err(format!("Cluster setup did not complete: {error}. Partial files are preserved in {}; choose a fresh directory for another setup attempt. No coordinator was started.", args.directory.display()).into());
    }
    println!(
        "Ready. Start the coordinator with: ecdlp cluster start --config \"{}\"",
        args.directory.join("cluster.json").display()
    );
    println!(
        "Workers can instead download the CUDA client and run: ecdlp cluster join --connect {}",
        match args.host.parse::<IpAddr>() {
            Ok(ip) => SocketAddr::new(ip, join_port).to_string(),
            Err(_) => format!("{}:{}", args.host, join_port),
        }
    );
    println!("Share the password stored in {} privately. Joined workers automatically check in for new assignments.",args.directory.join("join-password.txt").display());
    println!(
        "Copy each folder in {} to its own worker machine. In that folder run: ecdlp cluster start",
        args.directory.join("workers").display()
    );
    println!("Resume with the same start command. Keep the coordinator's tls/ folder private. Nothing has been submitted.");
    Ok(())
}

pub fn start(args: Start) -> Result<()> {
    match load(&config_path(args.config)?)? {
        Settings::Coordinator { mut server, .. } => {
            if args.devices.is_some() || args.backend.is_some() || args.replay_only {
                return Err(
                    "--devices, --backend and --replay-only require a worker profile".into(),
                );
            }
            if args.seconds.is_some() {
                server.max_seconds = args.seconds;
            }
            network::run(server)
        }
        Settings::Worker { mut worker } => {
            if let Some(devices) = args.devices {
                worker.devices = devices;
            }
            if let Some(seconds) = args.seconds {
                worker.seconds = seconds;
            }
            if let Some(backend) = args.backend {
                worker.backend = backend;
            }
            worker.replay_only |= args.replay_only;
            worker::run(worker)
        }
        Settings::Agent { mut agent } => {
            if let Some(devices) = args.devices {
                agent.devices = devices;
            }
            if let Some(seconds) = args.seconds {
                agent.seconds = Some(seconds);
            }
            if let Some(backend) = args.backend {
                agent.backend = backend;
            }
            hub::run_agent(agent, args.replay_only)
        }
    }
}

pub fn check(args: Check) -> Result<()> {
    let inspect = match load(&config_path(args.config)?)? {
        Settings::Coordinator { server, monitor } => {
            if args.offline {
                if let Some(path) = &server.dispatch {
                    return hub::offline(path);
                }
                let _lock = runtime::JobLock::acquire(&server.directory.join("coordinator.lock"))?;
                let context = Context::load(&server.directory)?;
                let journal = store::Store::open(&server.directory.join("points.log"), &context)?;
                println!("{}", journal.status());
                return Ok(());
            }
            if server.dispatch.is_some() {
                return hub::check_monitor(monitor);
            }
            monitor
        }
        Settings::Worker { worker } => {
            if args.offline {
                return Err("--offline requires a coordinator profile; a worker does not hold the shared journal".into());
            }
            network::InspectArgs {
                connect: worker.connect,
                server_name: worker.server_name,
                tls: worker.tls,
                job_id: worker.job_id,
            }
        }
        Settings::Agent { agent } => {
            if args.offline {
                return Err("--offline requires a coordinator profile".into());
            }
            return hub::check(&agent);
        }
    };
    network::inspect(inspect)
}
