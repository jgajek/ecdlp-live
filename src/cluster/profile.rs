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
    #[arg(long, default_value = "cluster.json")]
    config: PathBuf,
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
    #[arg(long, default_value = "cluster.json")]
    config: PathBuf,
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
    }
    Ok(settings)
}

pub fn init(args: Init) -> Result<()> {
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
        }
        // Publish the coordinator launch profile last: incomplete setup is not runnable.
        write(
            &args.directory.join("cluster.json"),
            Settings::Coordinator {
                server: network::Args {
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
                    server_name: args.host,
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
        "Copy each folder in {} to its own worker machine. In that folder run: ecdlp cluster start",
        args.directory.join("workers").display()
    );
    println!("Resume with the same start command. Keep the coordinator's tls/ folder private. Nothing has been submitted.");
    Ok(())
}

pub fn start(args: Start) -> Result<()> {
    match load(&args.config)? {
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
    }
}

pub fn check(args: Check) -> Result<()> {
    let inspect = match load(&args.config)? {
        Settings::Coordinator { monitor, .. } => monitor,
        Settings::Worker { worker } => network::InspectArgs {
            connect: worker.connect,
            server_name: worker.server_name,
            tls: worker.tls,
            job_id: worker.job_id,
        },
    };
    network::inspect(inspect)
}
