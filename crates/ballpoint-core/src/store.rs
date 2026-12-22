//! Content-addressed local store for Wasm modules and AOT artifacts.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

const MAX_REMOTE_WASM_BYTES: u64 = 16 * 1024 * 1024;

/// A Wasm module fetched from disk or cache and indexed by its BLAKE3 hash.
#[derive(Debug, Clone)]
pub struct LoadedArtifact {
    pub hash: String,
    pub bytes: Vec<u8>,
    pub cache_hit: bool,
    pub source_label: String,
}

impl LoadedArtifact {
    pub fn short_hash(&self) -> &str {
        &self.hash[..12.min(self.hash.len())]
    }
}

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("file not found: {0}")]
    NotFound(String),
    #[error("I/O error accessing `{path}`: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("content hash `blake3:{0}` is not in the local cache yet")]
    CacheMiss(String),
    #[error("cached artifact `{0}` failed BLAKE3 integrity verification")]
    IntegrityMismatch(String),
    #[error("failed to fetch `{url}`: {detail}")]
    Http { url: String, detail: String },
}

/// Content-addressed local cache (`<root>/objects/<blake3>.wasm` and `<root>/aot/<blake3>.cwasm`).
#[derive(Debug, Clone)]
pub struct ContentStore {
    root: PathBuf,
}

impl ContentStore {
    /// Open or create a store at `root`.
    pub fn new(root: PathBuf) -> Result<Self, StoreError> {
        let objects = root.join("objects");
        let aot = root.join("aot");
        fs::create_dir_all(&objects).map_err(|source| StoreError::Io {
            path: objects.display().to_string(),
            source,
        })?;
        fs::create_dir_all(&aot).map_err(|source| StoreError::Io {
            path: aot.display().to_string(),
            source,
        })?;
        Ok(Self { root })
    }

    /// Default cache location (`$XDG_CACHE_HOME/ballpoint` or `$HOME/.cache/ballpoint`).
    pub fn open_default() -> Result<Self, StoreError> {
        let base = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(std::env::temp_dir);
        Self::new(base.join("ballpoint"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Load a local `.wasm` file, hash it with BLAKE3, and persist it in the local cache.
    pub fn load_local_file(&self, path: &Path) -> Result<LoadedArtifact, StoreError> {
        if !path.exists() {
            return Err(StoreError::NotFound(path.display().to_string()));
        }
        let bytes = fs::read(path).map_err(|source| StoreError::Io {
            path: path.display().to_string(),
            source,
        })?;
        self.store_bytes(bytes, path.display().to_string())
    }

    /// Fetch a remote `.wasm` binary over HTTP/HTTPS, hash with BLAKE3, and cache locally.
    pub fn load_remote_url(&self, url: &str) -> Result<LoadedArtifact, StoreError> {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .build();
        let agent = ureq::Agent::new_with_config(config);
        let mut response = agent.get(url).call().map_err(|err| StoreError::Http {
            url: url.to_string(),
            detail: err.to_string(),
        })?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_REMOTE_WASM_BYTES)
            .read_to_vec()
            .map_err(|err| StoreError::Http {
                url: url.to_string(),
                detail: err.to_string(),
            })?;
        self.store_bytes(bytes, url.to_string())
    }

    fn store_bytes(&self, bytes: Vec<u8>, source_label: String) -> Result<LoadedArtifact, StoreError> {
        let hash = blake3::hash(&bytes).to_hex().to_string();
        let object_path = self.object_path(&hash);
        let cache_hit = object_path.exists();
        if !cache_hit {
            let tmp_path = object_path.with_extension("wasm.tmp");
            fs::write(&tmp_path, &bytes).map_err(|source| StoreError::Io {
                path: tmp_path.display().to_string(),
                source,
            })?;
            fs::rename(&tmp_path, &object_path).map_err(|source| StoreError::Io {
                path: object_path.display().to_string(),
                source,
            })?;
        }
        Ok(LoadedArtifact {
            hash,
            bytes,
            cache_hit,
            source_label,
        })
    }

    /// Load a previously cached module directly by its 64-char BLAKE3 hex hash.
    pub fn load_by_hash(&self, hash: &str) -> Result<LoadedArtifact, StoreError> {
        let object_path = self.object_path(hash);
        if !object_path.exists() {
            return Err(StoreError::CacheMiss(hash.to_string()));
        }
        let bytes = fs::read(&object_path).map_err(|source| StoreError::Io {
            path: object_path.display().to_string(),
            source,
        })?;
        let actual = blake3::hash(&bytes).to_hex().to_string();
        if actual != hash {
            return Err(StoreError::IntegrityMismatch(hash.to_string()));
        }
        Ok(LoadedArtifact {
            hash: actual,
            bytes,
            cache_hit: true,
            source_label: format!("blake3:{hash}"),
        })
    }

    /// Path for a cached Wasmtime AOT artifact matching this content hash and engine tag.
    pub fn aot_path(&self, hash: &str, engine_tag: &str) -> PathBuf {
        self.root.join("aot").join(format!("{hash}-{engine_tag}.cwasm"))
    }

    fn object_path(&self, hash: &str) -> PathBuf {
        self.root.join("objects").join(format!("{hash}.wasm"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_and_verifies_by_blake3_hash() {
        let dir = std::env::temp_dir().join(format!(
            "ballpoint-store-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let store = ContentStore::new(dir.join("cache")).unwrap();
        let wasm_path = dir.join("sample.wasm");
        let payload = b"\0asm\x01\0\0\0";
        fs::write(&wasm_path, payload).unwrap();

        let first = store.load_local_file(&wasm_path).unwrap();
        assert!(!first.cache_hit);
        assert_eq!(first.bytes, payload);

        let second = store.load_local_file(&wasm_path).unwrap();
        assert!(second.cache_hit);
        assert_eq!(first.hash, second.hash);

        let by_hash = store.load_by_hash(&first.hash).unwrap();
        assert!(by_hash.cache_hit);
        assert_eq!(by_hash.bytes, payload);

        let _ = fs::remove_dir_all(&dir);
    }
}
