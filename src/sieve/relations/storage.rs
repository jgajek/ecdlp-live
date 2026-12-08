//! Optional disk sharing. Expanded mathematical manifests and journal hashes
//! retain their original format; only the child manifest's storage changes.
use super::*;
use std::io::Read;

const POLICY: &str = "ecdlp-participant/sieve-batch-storage/v1";
const SHARED: &str = "ecdlp-participant/sieve-relation-manifest/v1";
const CONFIG: &str = "storage.json";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    schema: String,
    factor_base_sha256: String,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    schema: String,
    manifest: Manifest<String>,
}
enum Disk {
    Inline(Manifest),
    Shared(Reference),
}
pub(super) struct Pool {
    base: Arc<FactorBase>,
    hash: String,
    path: PathBuf,
    bytes: Vec<u8>,
}
fn valid_hash(hash: &str) -> Result<()> {
    if hash.len() != 64
        || !hash
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err("invalid shared factor-base digest".into());
    }
    Ok(())
}
fn pool_path(root: &Path, hash: &str) -> Result<PathBuf> {
    valid_hash(hash)?;
    Ok(root.join("bases").join(format!("{hash}.json")))
}
fn child_pool(directory: &Path, hash: &str) -> Result<PathBuf> {
    let jobs = directory
        .parent()
        .ok_or("shared child has no jobs directory")?;
    let name = directory
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid shared child name")?;
    if jobs.file_name().is_none_or(|n| n != "jobs")
        || name.len() != 6
        || !name.bytes().all(|c| c.is_ascii_digit())
        || name.parse::<u32>()? >= 4096
    {
        return Err("shared manifest must remain in its batch jobs/NNNNNN directory".into());
    }
    pool_path(jobs.parent().ok_or("shared child has no batch root")?, hash)
}
fn bounded_read(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(crate::sieve::MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > crate::sieve::MAX_BYTES {
        return Err("shared manifest or factor base exceeds 64 MiB".into());
    }
    Ok(bytes)
}
impl Pool {
    pub fn open(root: &Path, base: &VerifiedBase) -> Result<Option<Self>> {
        let config = root.join(CONFIG);
        if !config.try_exists()? {
            if root.join("bases").try_exists()? {
                return Err("shared base pool exists without its storage policy".into());
            }
            return Ok(None);
        }
        let policy: Policy = crate::sieve::read(&config)?;
        if policy.schema != POLICY {
            return Err("unsupported batch storage policy".into());
        }
        let hash = json_digest(base.0.as_ref())?;
        if hash != policy.factor_base_sha256 {
            return Err("shared base policy differs from the verified batch base".into());
        }
        Self::checked(root, base, hash).map(Some)
    }
    fn checked(root: &Path, base: &VerifiedBase, hash: String) -> Result<Self> {
        let path = pool_path(root, &hash)?;
        let bytes = bounded_read(&path)?;
        let saved: FactorBase = serde_json::from_slice(&bytes)?;
        // Compare complete canonical values, not just their digest. The token
        // covers this exact immutable object, already verified by the parent.
        if serde_json::to_vec(&saved)? != serde_json::to_vec(base.0.as_ref())? {
            return Err("shared base file differs from the verified batch base".into());
        }
        Ok(Self {
            base: base.0.clone(),
            hash,
            path,
            bytes,
        })
    }
    pub fn create(root: &Path, base: &VerifiedBase) -> Result<Self> {
        if root.join(CONFIG).try_exists()? {
            return Self::open(root, base)?.ok_or_else(|| "missing shared storage policy".into());
        }
        let hash = json_digest(base.0.as_ref())?;
        let path = pool_path(root, &hash)?;
        if !path.try_exists()? {
            runtime::atomic_json(&path, base.0.as_ref())?;
        }
        let pool = Self::checked(root, base, hash.clone())?;
        runtime::atomic_json(
            &root.join(CONFIG),
            &Policy {
                schema: POLICY.into(),
                factor_base_sha256: hash,
            },
        )?;
        Ok(pool)
    }
    fn unchanged(&self) -> Result<()> {
        if bounded_read(&self.path)? != self.bytes {
            return Err("shared factor-base file changed during this operation".into());
        }
        Ok(())
    }
    pub fn save_child(&self, directory: &Path, job: &Manifest) -> Result<()> {
        if child_pool(directory, &self.hash)? != self.path {
            return Err("shared child belongs to another base pool".into());
        }
        self.unchanged()?;
        runtime::atomic_json(
            &directory.join("manifest.json"),
            &Reference {
                schema: SHARED.into(),
                manifest: job.clone().bind_base(self.hash.clone()),
            },
        )
    }
}
pub(super) fn load(directory: &Path, pool: Option<&Pool>) -> Result<Manifest> {
    load_inner(directory, pool, pool.map(|_| true))
}
pub(super) fn load_mode(directory: &Path, shared: bool) -> Result<Manifest> {
    load_inner(directory, None, Some(shared))
}
fn load_inner(directory: &Path, pool: Option<&Pool>, shared: Option<bool>) -> Result<Manifest> {
    let bytes = bounded_read(&directory.join("manifest.json"))?;
    // Keep legacy inline reads on a single typed JSON parse. An untagged serde
    // enum first materializes the entire large base as an intermediate tree.
    // A compact wrapper instead fails the inline parse at its outer fields.
    let disk =
        match serde_json::from_slice::<Manifest>(&bytes) {
            Ok(job) => Disk::Inline(job),
            Err(inline) => Disk::Shared(serde_json::from_slice::<Reference>(&bytes).map_err(
                |shared| format!("invalid stored relation manifest ({inline}; {shared})"),
            )?),
        };
    if shared.is_some_and(|expected| expected != matches!(&disk, Disk::Shared(_))) {
        return Err("child storage mode differs from its batch plan".into());
    }
    match disk {
        Disk::Inline(job) if pool.is_none() => Ok(job),
        Disk::Inline(_) => Err("shared batch child has an inline manifest".into()),
        Disk::Shared(saved) => {
            if saved.schema != SHARED {
                return Err("unsupported shared relation manifest".into());
            }
            let path = child_pool(directory, &saved.manifest.factor_base)?;
            let base = if let Some(pool) = pool {
                if path != pool.path || saved.manifest.factor_base != pool.hash {
                    return Err("shared child differs from its batch base pool".into());
                }
                pool.unchanged()?;
                pool.base.clone()
            } else {
                let base: Arc<FactorBase> = crate::sieve::read(&path)?;
                if json_digest(base.as_ref())? != saved.manifest.factor_base {
                    return Err("shared factor-base digest mismatch".into());
                }
                base
            };
            Ok(saved.manifest.bind_base(base))
        }
    }
}
