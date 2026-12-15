//! `cache/index.json`: what has been downloaded, with its hash and size.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config::ensure_parent;
use crate::error::{FetchError, Result};

pub const INDEX_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry {
    /// Hex SHA-256 of the ZIP recorded on the first good download.
    pub sha256: String,
    pub size_bytes: u64,
    /// The URL that served it.
    pub url: String,
    /// Seconds since the Unix epoch.
    pub downloaded_unix: u64,
    /// True once the ZIP has been unpacked into `samples/<id>/`.
    pub unzipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheIndex {
    pub version: u32,
    pub samples: BTreeMap<String, IndexEntry>,
}

impl Default for CacheIndex {
    fn default() -> Self {
        CacheIndex {
            version: INDEX_VERSION,
            samples: BTreeMap::new(),
        }
    }
}

impl CacheIndex {
    /// Load the index; a missing or unreadable file gives an empty index
    /// (the cache is only a cache).
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<CacheIndex>(&b).ok())
            .filter(|i| i.version == INDEX_VERSION)
            .unwrap_or_default()
    }

    /// Write atomically: temp file, then rename over the old one.
    pub fn save(&self, path: &Path) -> Result<()> {
        ensure_parent(path).map_err(|e| FetchError::io(path, e))?;
        let tmp = path.with_extension("json.tmp");
        let body = serde_json::to_vec_pretty(self).expect("index serialises");
        std::fs::write(&tmp, body).map_err(|e| FetchError::io(&tmp, e))?;
        std::fs::rename(&tmp, path).map_err(|e| FetchError::io(path, e))
    }
}
