//! Private-CA mutual TLS. No anonymous clients, insecure bypass, or public roots.
use super::*;
use chrono::{Datelike, Days, Utc};
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use rustls::{
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName},
    ClientConfig, RootCertStore, ServerConfig,
};
use std::{
    io::{self, Read, Write},
    net::TcpStream,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

pub const ALPN: &[u8] = b"ecdlp-cluster/1";
pub fn read_file(path: &Path) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    fs::File::open(path)?.take(65537).read_to_end(&mut out)?;
    if out.len() > 65536 {
        return Err("TLS file exceeds 64 KiB".into());
    }
    Ok(out)
}
pub(super) fn private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    runtime::sync_parent(path)?;
    Ok(())
}
pub(super) fn private_dir(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)?;
    }
    #[cfg(not(unix))]
    fs::create_dir(path)?;
    Ok(())
}
fn params(name: &str, ca: bool) -> Result<CertificateParams> {
    let mut p = CertificateParams::new(if ca { vec![] } else { vec![name.to_owned()] })?;
    p.distinguished_name.push(DnType::CommonName, name);
    p.use_authority_key_identifier_extension = true;
    let now = Utc::now().date_naive();
    let before = now.checked_sub_days(Days::new(1)).ok_or("date underflow")?;
    let after = now
        .checked_add_days(Days::new(if ca { 1825 } else { 365 }))
        .ok_or("date overflow")?;
    p.not_before = rcgen::date_time_ymd(before.year(), before.month() as u8, before.day() as u8);
    p.not_after = rcgen::date_time_ymd(after.year(), after.month() as u8, after.day() as u8);
    p.is_ca = if ca {
        IsCa::Ca(BasicConstraints::Constrained(0))
    } else {
        IsCa::NoCa
    };
    p.key_usages = if ca {
        vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign]
    } else {
        vec![KeyUsagePurpose::DigitalSignature]
    };
    Ok(p)
}

/// Issue only a client-auth Ed25519 identity; enrollment never receives its private key.
pub(super) fn enroll(directory: &Path, public: &[u8]) -> Result<Vec<u8>> {
    use rcgen::{PublicKeyData, SignatureAlgorithm, PKCS_ED25519};
    struct Public<'a>(&'a [u8]);
    impl PublicKeyData for Public<'_> {
        fn der_bytes(&self) -> &[u8] {
            self.0
        }
        fn algorithm(&self) -> &'static SignatureAlgorithm {
            &PKCS_ED25519
        }
    }
    let bytes: [u8; 32] = public
        .try_into()
        .map_err(|_| "invalid enrollment public key")?;
    let point = curve25519_dalek::edwards::CompressedEdwardsY(bytes)
        .decompress()
        .ok_or("invalid enrollment public key")?;
    if !point.is_torsion_free() || point.is_small_order() {
        return Err("invalid enrollment public key".into());
    }
    let key = KeyPair::try_from(read_file(&directory.join("ca.key"))?)?;
    let ca = params("ecdlp private cluster CA", true)?;
    let issuer = Issuer::from_params(&ca, key);
    let mut leaf = params("enrolled worker", false)?;
    leaf.subject_alt_names.clear();
    leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
    Ok(leaf.signed_by(&Public(public), &issuer)?.der().to_vec())
}
pub(super) fn validate_names(server_name: &str, workers: &[String]) -> Result<()> {
    let _: ServerName<'static> = server_name.to_owned().try_into()?;
    let mut unique = std::collections::HashSet::new();
    if workers.is_empty() || workers.len() > 1024 {
        return Err("choose 1–1024 worker certificate names".into());
    }
    for worker in workers {
        let name = worker.to_ascii_lowercase();
        let device = matches!(name.as_str(), "con" | "prn" | "aux" | "nul")
            || (name.len() == 4
                && (name.starts_with("com") || name.starts_with("lpt"))
                && matches!(name.as_bytes()[3], b'1'..=b'9'));
        if name == "server"
            || device
            || worker.is_empty()
            || worker.len() > 32
            || !worker
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            || !unique.insert(name)
        {
            return Err(
                "worker names must be unique ignoring ASCII case, 1–32 letters/digits/underscores; server and Windows device names are reserved".into(),
            );
        }
    }
    Ok(())
}
pub fn init(directory: &Path, server_name: &str, workers: &[String]) -> Result<()> {
    validate_names(server_name, workers)?;
    let ca_key = KeyPair::generate()?;
    let ca_params = params("ecdlp private cluster CA", true)?;
    let ca = ca_params.self_signed(&ca_key)?;
    let issuer = Issuer::from_params(&ca_params, &ca_key);
    let server_key = KeyPair::generate()?;
    let mut server_params = params(server_name, false)?;
    server_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let server = server_params.signed_by(&server_key, &issuer)?;
    // Refuse an existing directory rather than overwrite identity/key material.
    private_dir(directory)?;
    private_file(&directory.join("ca.der"), ca.der())?;
    private_file(&directory.join("ca.key"), &ca_key.serialize_der())?;
    private_dir(&directory.join("server"))?;
    for (name, data) in [
        ("ca.der", ca.der().as_ref()),
        ("identity.der", server.der().as_ref()),
        ("identity.key", server_key.serialize_der().as_slice()),
    ] {
        private_file(&directory.join("server").join(name), data)?;
    }
    for worker in workers {
        let key = KeyPair::generate()?;
        let mut p = params(&format!("{worker}.ecdlp.invalid"), false)?;
        // Worker identity is certificate-bound, not a DNS name. Labels may
        // contain underscores and must not become invalid DNS SAN entries.
        p.subject_alt_names.clear();
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
        let cert = p.signed_by(&key, &issuer)?;
        let folder = directory.join(worker);
        private_dir(&folder)?;
        private_file(&folder.join("ca.der"), ca.der())?;
        private_file(&folder.join("identity.der"), cert.der())?;
        private_file(&folder.join("identity.key"), &key.serialize_der())?;
        private_file(&folder.join("server-name.txt"), server_name.as_bytes())?;
    }
    println!("Created private TLS identities in {}. Copy only each worker's own folder to that machine; keep ca.key private.",directory.display());
    Ok(())
}
fn roots(directory: &Path) -> Result<RootCertStore> {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(read_file(&directory.join("ca.der"))?))?;
    Ok(roots)
}
fn identity(directory: &Path) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>)> {
    Ok((
        vec![CertificateDer::from(read_file(
            &directory.join("identity.der"),
        )?)],
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(read_file(
            &directory.join("identity.key"),
        )?)),
    ))
}
#[allow(deprecated)] // Reuse the pinned native ring provider already used by HTTPS.
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}
pub fn server(directory: &Path) -> Result<Arc<ServerConfig>> {
    let provider = provider();
    let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
        Arc::new(roots(directory)?),
        provider.clone(),
    )
    .build()?;
    let (cert, key) = identity(directory)?;
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(verifier)
        .with_single_cert(cert, key)?;
    config.alpn_protocols = vec![ALPN.to_vec()];
    Ok(Arc::new(config))
}
pub fn client(directory: &Path) -> Result<Arc<ClientConfig>> {
    client_material(
        read_file(&directory.join("ca.der"))?,
        read_file(&directory.join("identity.der"))?,
        read_file(&directory.join("identity.key"))?,
    )
}
pub(super) fn client_material(
    ca: Vec<u8>,
    certificate: Vec<u8>,
    key: Vec<u8>,
) -> Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(ca))?;
    let mut config = ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_root_certificates(roots)
        .with_client_auth_cert(
            vec![CertificateDer::from(certificate)],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
        )?;
    config.alpn_protocols = vec![ALPN.to_vec()];
    Ok(Arc::new(config))
}
/// Bounded wall time for an entire TLS/frame operation, including a trickling peer.
pub struct Socket {
    stream: TcpStream,
    deadline: Instant,
    stop: Arc<AtomicBool>,
}
impl Socket {
    pub fn new(stream: TcpStream, stop: Arc<AtomicBool>) -> Result<Self> {
        // Accepted sockets can inherit a nonblocking listener's mode on Windows.
        // Use timed blocking I/O so an idle peer cannot cause a busy-spin loop.
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_millis(100)))?;
        stream.set_write_timeout(Some(Duration::from_millis(100)))?;
        Ok(Self {
            stream,
            deadline: Instant::now() + Duration::from_secs(10),
            stop,
        })
    }
    pub fn arm(&mut self, seconds: u64) {
        self.deadline = Instant::now() + Duration::from_secs(seconds);
    }
    fn check(&self) -> io::Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "cluster stopping",
            ));
        }
        if Instant::now() >= self.deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "cluster operation deadline",
            ));
        }
        Ok(())
    }
}
impl Read for Socket {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            self.check()?;
            match self.stream.read(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue
                }
                value => return value,
            }
        }
    }
}
impl Write for Socket {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        loop {
            self.check()?;
            match self.stream.write(buf) {
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue
                }
                value => return value,
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.check()?;
        self.stream.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nonportable_worker_names_fail_before_creating_private_material() {
        let path = std::env::temp_dir().join(format!(
            "ecdlp-tls-names-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap()
        ));
        for names in [
            vec!["SERVER"],
            vec!["Worker", "worker"],
            vec!["CON"],
            vec!["lpt1"],
            vec!["../other"],
        ] {
            assert!(init(
                &path,
                "localhost",
                &names.into_iter().map(str::to_owned).collect::<Vec<_>>()
            )
            .is_err());
            assert!(!path.exists());
        }
    }
    #[test]
    fn operation_deadline_bounds_a_trickling_peer_and_stop_is_not_retried() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let connection = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut peer, _) = listener.accept().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let peer_stop = stop.clone();
        let writer = std::thread::spawn(move || {
            for _ in 0..100 {
                if peer_stop.load(Ordering::Relaxed) || peer.write_all(&[1]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(3));
            }
        });
        let mut socket = Socket::new(connection, stop.clone()).unwrap();
        socket.deadline = Instant::now() + Duration::from_millis(40);
        let started = Instant::now();
        let error = socket.read_exact(&mut [0; 1024]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(1));
        stop.store(true, Ordering::Relaxed);
        assert_eq!(
            socket.read_exact(&mut [0; 1]).unwrap_err().kind(),
            io::ErrorKind::ConnectionAborted
        );
        writer.join().unwrap();
    }
}
