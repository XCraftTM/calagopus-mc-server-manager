//! Abstract access to a server's files. The panel implementation talks to Wings; tests use a local
//! directory.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub directory: bool,
    pub size: u64,
    /// Unix milliseconds.
    pub modified: i64,
}

#[async_trait::async_trait]
pub trait ServerFs: Send + Sync {
    /// Reads a whole file. `Ok(None)` when it does not exist.
    async fn read(&self, path: &str, max_size: u64) -> anyhow::Result<Option<Vec<u8>>>;
    async fn write(&self, path: &str, data: Vec<u8>) -> anyhow::Result<()>;
    /// Lists a directory. `Ok(None)` when it does not exist.
    async fn list(&self, dir: &str) -> anyhow::Result<Option<Vec<Entry>>>;
    /// SHA-256 of a file (hex). `Ok(None)` when it does not exist.
    async fn sha256(&self, path: &str) -> anyhow::Result<Option<String>>;
    async fn create_dir(&self, path: &str) -> anyhow::Result<()>;
    /// Deletes files or folders (names inside `dir`).
    async fn delete(&self, dir: &str, names: &[String]) -> anyhow::Result<()>;
    /// Renames (or moves: `to` may name another folder) `from` to `to` inside `dir`. Fails when
    /// `to` exists.
    async fn rename(&self, dir: &str, from: &str, to: &str) -> anyhow::Result<()>;
    /// Hashes of several files at once, by path. `algorithm`: `sha1`, `sha256` or `curseforge`
    /// (CurseForge's MurmurHash2 fingerprint, as a decimal number).
    async fn fingerprints(&self, paths: &[String], algorithm: &str) -> anyhow::Result<std::collections::HashMap<String, String>>;
}

pub async fn read_string(fs: &dyn ServerFs, path: &str, max_size: u64) -> anyhow::Result<Option<String>> {
    Ok(fs.read(path, max_size).await?.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

pub async fn read_json<T: serde::de::DeserializeOwned>(fs: &dyn ServerFs, path: &str) -> Option<T> {
    let bytes = fs.read(path, 32 * 1024 * 1024).await.ok()??;
    serde_json::from_slice(&bytes).ok()
}

/// Like [`read_json`], but only a missing (or blank) file returns `Ok(None)`. I/O errors and
/// corrupt JSON fail instead of silently looking empty.
pub async fn read_json_strict<T: serde::de::DeserializeOwned>(fs: &dyn ServerFs, path: &str) -> anyhow::Result<Option<T>> {
    let Some(bytes) = fs.read(path, 32 * 1024 * 1024).await? else {
        return Ok(None);
    };
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&bytes).map_err(|e| anyhow::anyhow!("{path}: invalid JSON ({e})"))?))
}

pub async fn exists_dir(fs: &dyn ServerFs, path: &str) -> bool {
    matches!(fs.list(path).await, Ok(Some(_)))
}

/// Local directory implementation (tests and tooling).
pub struct LocalFs(pub PathBuf);

impl LocalFs {
    fn resolve(&self, path: &str) -> PathBuf {
        self.0.join(path.trim_start_matches('/'))
    }
}

#[async_trait::async_trait]
impl ServerFs for LocalFs {
    async fn read(&self, path: &str, max_size: u64) -> anyhow::Result<Option<Vec<u8>>> {
        match tokio::fs::read(self.resolve(path)).await {
            Ok(b) if b.len() as u64 > max_size => anyhow::bail!("file too large"),
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    async fn write(&self, path: &str, data: Vec<u8>) -> anyhow::Result<()> {
        let p = self.resolve(path);
        if let Some(parent) = p.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        tokio::fs::write(p, data).await?;
        Ok(())
    }

    async fn list(&self, dir: &str) -> anyhow::Result<Option<Vec<Entry>>> {
        let mut rd = match tokio::fs::read_dir(self.resolve(dir)).await {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        while let Some(e) = rd.next_entry().await? {
            let meta = e.metadata().await?;
            out.push(Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                directory: meta.is_dir(),
                size: meta.len(),
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or_default(),
            });
        }
        Ok(Some(out))
    }

    async fn sha256(&self, path: &str) -> anyhow::Result<Option<String>> {
        use sha2::Digest;
        Ok(self.read(path, u64::MAX).await?.map(|b| hex::encode(sha2::Sha256::digest(&b))))
    }

    async fn create_dir(&self, path: &str) -> anyhow::Result<()> {
        tokio::fs::create_dir_all(self.resolve(path)).await?;
        Ok(())
    }

    async fn delete(&self, dir: &str, names: &[String]) -> anyhow::Result<()> {
        for n in names {
            let p = self.resolve(dir).join(n);
            if p.is_dir() {
                tokio::fs::remove_dir_all(p).await?;
            } else {
                tokio::fs::remove_file(p).await?;
            }
        }
        Ok(())
    }

    async fn rename(&self, dir: &str, from: &str, to: &str) -> anyhow::Result<()> {
        let to = self.resolve(dir).join(to);
        // like Wings: an existing target isn't replaced
        if tokio::fs::try_exists(&to).await.unwrap_or(false) {
            anyhow::bail!("{} exists", to.display());
        }
        tokio::fs::rename(self.resolve(dir).join(from), to).await?;
        Ok(())
    }

    async fn fingerprints(&self, paths: &[String], algorithm: &str) -> anyhow::Result<std::collections::HashMap<String, String>> {
        use sha2::Digest;
        let mut out = std::collections::HashMap::new();
        for p in paths {
            let Some(bytes) = self.read(p, u64::MAX).await? else { continue };
            let v = match algorithm {
                "sha1" => hex::encode(sha1::Sha1::digest(&bytes)),
                "sha256" => hex::encode(sha2::Sha256::digest(&bytes)),
                "curseforge" => crate::content::jar::curseforge_fingerprint(&bytes).to_string(),
                _ => anyhow::bail!("unknown algorithm"),
            };
            out.insert(p.clone(), v);
        }
        Ok(out)
    }
}

/// Joins path segments with `/`, without producing `//` or leading slashes.
pub fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .flat_map(|p| p.split('/'))
        .filter(|p| !p.is_empty() && *p != ".")
        .collect::<Vec<_>>()
        .join("/")
}

/// Rejects any user-provided path segment that could escape its directory.
pub fn safe_segment(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains('/') && !s.contains('\\') && !s.contains('\0')
}
