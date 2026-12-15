use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tuning knobs for [`crate::Fetcher`]. [`FetchConfig::new`] gives the
/// defaults from the plan: one request every 2 seconds per host, 4 retries
/// with exponential back-off, `http` upgraded to `https`.
#[derive(Debug, Clone)]
pub struct FetchConfig {
    /// Root of the app's data folder. Samples go to `<data>/samples/<id>/`,
    /// the cache to `<data>/cache/`.
    pub data_dir: PathBuf,
    /// Never touch the network; only already-downloaded samples succeed.
    pub offline: bool,
    /// Minimum gap between two requests to the same host.
    pub min_host_interval: Duration,
    /// Retries per URL after the first attempt.
    pub max_retries: u32,
    /// First retry delay; doubles each retry.
    pub retry_base: Duration,
    /// Upper bound for any single back-off delay.
    pub max_backoff: Duration,
    /// Back-off when the site says "Limit Is Reached" or answers 429/503
    /// without a `Retry-After`; doubles each time.
    pub limit_backoff: Duration,
    /// Samples downloaded at the same time (the shared queue's width).
    pub max_parallel: usize,
    /// Try `https://` first for `http://` links, falling back to `http://`.
    pub upgrade_http: bool,
    /// Honour the system / environment proxy settings.
    pub use_system_proxy: bool,
    pub connect_timeout: Duration,
    /// Abort a request when no bytes arrive for this long.
    pub read_timeout: Duration,
    pub user_agent: String,
}

impl FetchConfig {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        FetchConfig {
            data_dir: data_dir.into(),
            offline: false,
            min_host_interval: Duration::from_secs(2),
            max_retries: 4,
            retry_base: Duration::from_secs(2),
            max_backoff: Duration::from_secs(120),
            limit_backoff: Duration::from_secs(15),
            max_parallel: 2,
            upgrade_http: true,
            use_system_proxy: true,
            connect_timeout: Duration::from_secs(20),
            read_timeout: Duration::from_secs(60),
            user_agent: format!("qs-trainer/{}", env!("CARGO_PKG_VERSION")),
        }
    }

    /// `<data>/samples`
    pub fn samples_dir(&self) -> PathBuf {
        self.data_dir.join("samples")
    }

    /// `<data>/samples/<id>`
    pub fn sample_dir(&self, id: &str) -> PathBuf {
        self.samples_dir().join(id)
    }

    /// `<data>/cache`
    pub fn cache_dir(&self) -> PathBuf {
        self.data_dir.join("cache")
    }

    pub(crate) fn index_path(&self) -> PathBuf {
        self.cache_dir().join("index.json")
    }

    pub(crate) fn zip_path(&self, id: &str) -> PathBuf {
        self.cache_dir().join("zips").join(format!("{id}.zip"))
    }

    pub(crate) fn part_path(&self, id: &str) -> PathBuf {
        self.cache_dir()
            .join("partial")
            .join(format!("{id}.zip.part"))
    }

    pub(crate) fn backoff(&self, base: Duration, attempt: u32) -> Duration {
        let factor = 2u32.saturating_pow(attempt.min(16));
        base.saturating_mul(factor).min(self.max_backoff)
    }
}

pub(crate) fn ensure_parent(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}
