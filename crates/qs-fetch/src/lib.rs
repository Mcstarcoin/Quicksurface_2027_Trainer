//! `qs-fetch`: the sample-file downloader for qs-trainer.
//!
//! [`Fetcher::ensure`] downloads one sample ZIP from `content/samples.toml`
//! and unpacks it into `<data>/samples/<id>/`, with:
//!
//! - one shared queue and at most one request every 2 seconds per host;
//! - back-off on HTTP 429/503 or the site's "Limit Is Reached" page;
//! - resume with HTTP `Range`, 4 retries with exponential back-off;
//! - the `urls` tried in order, `http` upgraded to `https` with fallback;
//! - SHA-256 checked against the registry or recorded on first download in
//!   `cache/index.json`;
//! - safe unzip (no absolute paths, `..` or symlinks) and offline mode.
//!
//! ```no_run
//! # async fn demo() -> qs_fetch::Result<()> {
//! use futures_util::StreamExt;
//! use qs_fetch::{load_samples_file, FetchConfig, Fetcher, Progress};
//!
//! let samples = load_samples_file("content/samples.toml".as_ref())?;
//! let fetcher = Fetcher::new(FetchConfig::new("/tmp/qs-data"), samples)?;
//! let mut events = fetcher.ensure("turbine");
//! while let Some(p) = events.next().await {
//!     if let Progress::Done { dir } = &p {
//!         println!("ready in {}", dir.display());
//!     }
//! }
//! # Ok(()) }
//! ```

mod config;
mod error;
mod fetcher;
mod index;
mod limiter;
mod registry;
mod unzip;

pub use config::FetchConfig;
pub use error::{FetchError, Result};
pub use fetcher::{hash_file, Fetcher, Progress, LIMIT_PAGE_MARKER};
pub use index::{CacheIndex, IndexEntry};
pub use registry::{
    load_samples_file, parse_samples_toml, resolve_targets, LessonRef, SampleSource,
};
pub use unzip::safe_unzip;
