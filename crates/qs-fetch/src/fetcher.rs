//! The download queue: rate limit, resume, retry, host fallback, hashing and
//! unpacking, behind [`Fetcher::ensure`].

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{Stream, StreamExt};
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, RANGE, RETRY_AFTER};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, Mutex, Semaphore};
use tokio::time::Instant;
use tokio_stream::wrappers::UnboundedReceiverStream;

use crate::config::{ensure_parent, FetchConfig};
use crate::error::{FetchError, Result};
use crate::index::{CacheIndex, IndexEntry};
use crate::limiter::HostLimiter;
use crate::registry::{is_safe_id, SampleSource};
use crate::unzip::safe_unzip;

/// The text the QUICKSURFACE site shows when it throttles a client.
pub const LIMIT_PAGE_MARKER: &str = "Limit Is Reached";

/// Progress of one [`Fetcher::ensure`] call. The last event is always
/// [`Progress::Done`] or [`Progress::Failed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Waiting for a free slot in the shared download queue.
    Queued,
    /// Already downloaded and unpacked; nothing to do.
    Cached,
    /// Waiting for the per-host rate limit.
    RateLimited { host: String, wait: Duration },
    /// Sending a request.
    Connecting { url: String },
    /// Bytes are arriving. `received` counts resumed bytes too.
    Downloading {
        url: String,
        received: u64,
        total: Option<u64>,
    },
    /// An attempt failed and another one follows after `wait`.
    Retrying {
        attempt: u32,
        wait: Duration,
        reason: String,
    },
    /// Giving up on one URL and trying the next.
    FallingBack { from: String, reason: String },
    /// Checking the SHA-256.
    Verifying,
    /// Unpacking into the sample folder.
    Unzipping,
    /// The sample is ready in `dir`.
    Done { dir: PathBuf },
    /// The sample could not be made ready.
    Failed { message: String },
}

impl Progress {
    /// True for [`Progress::Done`] and [`Progress::Failed`].
    pub fn is_final(&self) -> bool {
        matches!(self, Progress::Done { .. } | Progress::Failed { .. })
    }
}

#[derive(Clone, Default)]
struct Reporter(Option<mpsc::UnboundedSender<Progress>>);

impl Reporter {
    fn send(&self, p: Progress) {
        if let Some(tx) = &self.0 {
            let _ = tx.send(p);
        }
    }
}

/// Why one HTTP attempt did not produce a good file.
enum Step {
    /// Transient: try the same URL again after a back-off.
    Retry(String),
    /// Could not connect at all (DNS, refused, TLS). Retried, except on an
    /// `https` upgrade, where we fall back to the original `http` link.
    Connect(String),
    /// The site is throttling us.
    Limited {
        reason: String,
        retry_after: Option<Duration>,
    },
    /// This URL will not work (404, wrong content); try the next one.
    NextSource(String),
}

/// Downloads sample ZIPs and unpacks them into `<data>/samples/<id>/`.
///
/// Cheap to clone; all clones share one queue, one rate limiter and one
/// cache index. Must be used inside a Tokio runtime.
#[derive(Clone)]
pub struct Fetcher {
    inner: Arc<Inner>,
}

struct Inner {
    config: FetchConfig,
    client: reqwest::Client,
    samples: HashMap<String, SampleSource>,
    order: Vec<String>,
    limiter: HostLimiter,
    queue: Semaphore,
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    index: Mutex<CacheIndex>,
}

impl Fetcher {
    /// Build a fetcher for the given samples (usually from
    /// `content/samples.toml`).
    pub fn new(config: FetchConfig, samples: Vec<SampleSource>) -> Result<Self> {
        let mut builder = reqwest::Client::builder()
            .user_agent(config.user_agent.clone())
            .connect_timeout(config.connect_timeout)
            .read_timeout(config.read_timeout);
        if !config.use_system_proxy {
            builder = builder.no_proxy();
        }
        let client = builder
            .build()
            .map_err(|e| FetchError::Client(e.to_string()))?;
        let mut map = HashMap::new();
        let mut order = Vec::new();
        for s in samples {
            if !is_safe_id(&s.id) {
                return Err(FetchError::Registry(format!("unsafe sample id `{}`", s.id)));
            }
            order.push(s.id.clone());
            map.insert(s.id.clone(), s);
        }
        let index = CacheIndex::load(&config.index_path());
        Ok(Fetcher {
            inner: Arc::new(Inner {
                limiter: HostLimiter::new(config.min_host_interval),
                queue: Semaphore::new(config.max_parallel.max(1)),
                config,
                client,
                samples: map,
                order,
                locks: Mutex::new(HashMap::new()),
                index: Mutex::new(index),
            }),
        })
    }

    pub fn config(&self) -> &FetchConfig {
        &self.inner.config
    }

    /// Sample ids in registry order.
    pub fn sample_ids(&self) -> &[String] {
        &self.inner.order
    }

    pub fn sample(&self, id: &str) -> Option<&SampleSource> {
        self.inner.samples.get(id)
    }

    /// Where `id` is (or will be) unpacked.
    pub fn sample_dir(&self, id: &str) -> PathBuf {
        self.inner.config.sample_dir(id)
    }

    /// True if `id` is downloaded, verified and unpacked.
    pub async fn is_ready(&self, id: &str) -> bool {
        let Some(s) = self.inner.samples.get(id) else {
            return false;
        };
        let index = self.inner.index.lock().await;
        self.unpacked_ok(s, &index)
    }

    /// A copy of `cache/index.json` as it is now.
    pub async fn index(&self) -> CacheIndex {
        self.inner.index.lock().await.clone()
    }

    /// Make sample `id` ready, reporting progress. The stream ends after a
    /// [`Progress::Done`] (with the unpacked folder) or [`Progress::Failed`].
    /// The work runs on a spawned task, so dropping the stream does not
    /// cancel it.
    pub fn ensure(&self, id: &str) -> impl Stream<Item = Progress> + Send + Unpin + 'static {
        let (tx, rx) = mpsc::unbounded_channel();
        let this = self.clone();
        let id = id.to_string();
        tokio::spawn(async move {
            let rep = Reporter(Some(tx));
            match this.run(&id, &rep).await {
                Ok(dir) => rep.send(Progress::Done { dir }),
                Err(e) => rep.send(Progress::Failed {
                    message: e.to_string(),
                }),
            }
        });
        UnboundedReceiverStream::new(rx)
    }

    /// Like [`Fetcher::ensure`] without progress: the unpacked folder or the
    /// error.
    pub async fn ensure_wait(&self, id: &str) -> Result<PathBuf> {
        self.run(id, &Reporter::default()).await
    }

    /// Like [`Fetcher::ensure`], calling `on_progress` for every event.
    pub async fn ensure_with<F>(&self, id: &str, mut on_progress: F) -> Result<PathBuf>
    where
        F: FnMut(Progress) + Send,
    {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let rep = Reporter(Some(tx));
        let work = self.run(id, &rep);
        tokio::pin!(work);
        loop {
            tokio::select! {
                biased;
                Some(p) = rx.recv() => on_progress(p),
                res = &mut work => {
                    // Everything sent before `run` returned is already queued.
                    while let Ok(p) = rx.try_recv() {
                        on_progress(p);
                    }
                    return res;
                }
            }
        }
    }

    fn unpacked_ok(&self, s: &SampleSource, index: &CacheIndex) -> bool {
        let Some(entry) = index.samples.get(&s.id) else {
            return false;
        };
        entry.unzipped
            && (s.sha256.is_empty() || s.sha256.eq_ignore_ascii_case(&entry.sha256))
            && self.inner.config.sample_dir(&s.id).is_dir()
    }

    async fn run(&self, id: &str, rep: &Reporter) -> Result<PathBuf> {
        let s = self
            .inner
            .samples
            .get(id)
            .ok_or_else(|| FetchError::UnknownSample(id.to_string()))?
            .clone();

        // One worker per sample id: a shared ZIP asked for twice is fetched once.
        let lock = {
            let mut locks = self.inner.locks.lock().await;
            locks.entry(s.id.clone()).or_default().clone()
        };
        let _guard = lock.lock().await;
        let cfg = &self.inner.config;
        let dir = cfg.sample_dir(&s.id);

        if self.unpacked_ok(&s, &*self.inner.index.lock().await) {
            rep.send(Progress::Cached);
            return Ok(dir);
        }

        // A cached ZIP that still matches its recorded hash only needs unpacking.
        let zip_path = cfg.zip_path(&s.id);
        let recorded = self.inner.index.lock().await.samples.get(&s.id).cloned();
        if let Some(entry) = recorded {
            if zip_path.is_file()
                && (s.sha256.is_empty() || s.sha256.eq_ignore_ascii_case(&entry.sha256))
            {
                rep.send(Progress::Verifying);
                let (sha, _) = hash_file_async(zip_path.clone()).await?;
                if sha == entry.sha256 {
                    self.unpack(&s, rep).await?;
                    return Ok(dir);
                }
            }
        }

        if cfg.offline {
            return Err(FetchError::Offline(s.id.clone()));
        }

        rep.send(Progress::Queued);
        let _permit = self
            .inner
            .queue
            .acquire()
            .await
            .map_err(|e| FetchError::Task(e.to_string()))?;
        let (part, url, sha, size) = self.download(&s, rep).await?;

        ensure_parent(&zip_path).map_err(|e| FetchError::io(&zip_path, e))?;
        std::fs::rename(&part, &zip_path).map_err(|e| FetchError::io(&zip_path, e))?;
        self.update_index(&s.id, |_| IndexEntry {
            sha256: sha,
            size_bytes: size,
            url,
            downloaded_unix: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            unzipped: false,
        })
        .await?;

        self.unpack(&s, rep).await?;
        Ok(dir)
    }

    async fn update_index<F>(&self, id: &str, f: F) -> Result<()>
    where
        F: FnOnce(Option<&IndexEntry>) -> IndexEntry,
    {
        let mut index = self.inner.index.lock().await;
        let entry = f(index.samples.get(id));
        index.samples.insert(id.to_string(), entry);
        index.save(&self.inner.config.index_path())
    }

    async fn unpack(&self, s: &SampleSource, rep: &Reporter) -> Result<()> {
        rep.send(Progress::Unzipping);
        let cfg = &self.inner.config;
        let zip_path = cfg.zip_path(&s.id);
        let dest = cfg.sample_dir(&s.id);
        let tmp = cfg.samples_dir().join(format!(".{}.partial", s.id));
        let (tmp2, dest2) = (tmp.clone(), dest.clone());
        tokio::task::spawn_blocking(move || -> Result<()> {
            if tmp2.exists() {
                std::fs::remove_dir_all(&tmp2).map_err(|e| FetchError::io(&tmp2, e))?;
            }
            if let Err(e) = safe_unzip(&zip_path, &tmp2) {
                let _ = std::fs::remove_dir_all(&tmp2);
                return Err(e);
            }
            if dest2.exists() {
                std::fs::remove_dir_all(&dest2).map_err(|e| FetchError::io(&dest2, e))?;
            }
            std::fs::rename(&tmp2, &dest2).map_err(|e| FetchError::io(&dest2, e))
        })
        .await
        .map_err(|e| FetchError::Task(e.to_string()))??;
        self.update_index(&s.id, |old| {
            let mut e = old.cloned().expect("index entry written before unpacking");
            e.unzipped = true;
            e
        })
        .await
    }

    /// Try every URL (with `https` upgrades) until one gives a verified file.
    /// Returns the part file, the URL used, its SHA-256 and size.
    async fn download(
        &self,
        s: &SampleSource,
        rep: &Reporter,
    ) -> Result<(PathBuf, String, String, u64)> {
        if s.urls.is_empty() {
            return Err(FetchError::NoUrls { id: s.id.clone() });
        }
        let mut last = String::new();
        for (url, upgraded) in candidates(&s.urls, self.inner.config.upgrade_http) {
            match self.try_url(s, &url, upgraded, rep).await {
                Ok(done) => return Ok(done),
                Err(reason) => {
                    rep.send(Progress::FallingBack {
                        from: url.clone(),
                        reason: reason.clone(),
                    });
                    last = format!("{url}: {reason}");
                }
            }
        }
        Err(FetchError::AllSourcesFailed {
            id: s.id.clone(),
            last,
        })
    }

    async fn try_url(
        &self,
        s: &SampleSource,
        url: &str,
        upgraded: bool,
        rep: &Reporter,
    ) -> std::result::Result<(PathBuf, String, String, u64), String> {
        let cfg = &self.inner.config;
        let host = host_key(url).ok_or_else(|| format!("bad URL `{url}`"))?;
        let part = cfg.part_path(&s.id);
        ensure_parent(&part).map_err(|e| e.to_string())?;
        let mut last = String::new();
        for attempt in 0..=cfg.max_retries {
            let wait = self.inner.limiter.wait_for(&host).await;
            if wait > Duration::from_millis(50) {
                rep.send(Progress::RateLimited {
                    host: host.clone(),
                    wait,
                });
            }
            self.inner.limiter.acquire(&host).await;
            rep.send(Progress::Connecting {
                url: url.to_string(),
            });

            let step = match self.attempt(url, &part, rep).await {
                Ok(()) => match self.verify(s, &part, rep).await {
                    Ok((sha, size)) => return Ok((part, url.to_string(), sha, size)),
                    Err(step) => step,
                },
                Err(step) => step,
            };
            let more = attempt < cfg.max_retries;
            match step {
                Step::NextSource(reason) => return Err(reason),
                Step::Connect(reason) if upgraded => return Err(reason),
                Step::Retry(reason) | Step::Connect(reason) => {
                    last = reason.clone();
                    if more {
                        let wait = cfg.backoff(cfg.retry_base, attempt);
                        rep.send(Progress::Retrying {
                            attempt: attempt + 1,
                            wait,
                            reason,
                        });
                        tokio::time::sleep(wait).await;
                    }
                }
                Step::Limited {
                    reason,
                    retry_after,
                } => {
                    last = reason.clone();
                    let wait = retry_after
                        .unwrap_or_else(|| cfg.backoff(cfg.limit_backoff, attempt))
                        .min(cfg.max_backoff);
                    // The pause applies to the whole host, not just this file.
                    self.inner.limiter.penalize(&host, wait).await;
                    if more {
                        rep.send(Progress::Retrying {
                            attempt: attempt + 1,
                            wait,
                            reason,
                        });
                    }
                }
            }
        }
        Err(format!(
            "gave up after {} attempts: {last}",
            cfg.max_retries + 1
        ))
    }

    /// One HTTP request, resuming `part` if it has bytes.
    async fn attempt(
        &self,
        url: &str,
        part: &Path,
        rep: &Reporter,
    ) -> std::result::Result<(), Step> {
        let have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
        let mut req = self.inner.client.get(url);
        if have > 0 {
            req = req.header(RANGE, format!("bytes={have}-"));
        }
        let resp = req.send().await.map_err(|e| {
            if e.is_connect() {
                Step::Connect(error_chain(&e))
            } else {
                Step::Retry(error_chain(&e))
            }
        })?;

        let status = resp.status().as_u16();
        match status {
            200 | 206 => {}
            429 | 503 => {
                return Err(Step::Limited {
                    reason: format!("HTTP {status}"),
                    retry_after: retry_after(&resp),
                })
            }
            416 => {
                let _ = std::fs::remove_file(part);
                return Err(Step::Retry(
                    "HTTP 416 for resumed download; restarting".into(),
                ));
            }
            408 | 500..=599 => return Err(Step::Retry(format!("HTTP {status}"))),
            _ => return Err(Step::NextSource(format!("HTTP {status}"))),
        }

        let is_html = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().contains("text/html"));
        if is_html {
            let body = resp.text().await.unwrap_or_default();
            return Err(if body.contains(LIMIT_PAGE_MARKER) {
                Step::Limited {
                    reason: format!("site says \"{LIMIT_PAGE_MARKER}\""),
                    retry_after: None,
                }
            } else {
                Step::NextSource("server sent a web page instead of a ZIP".into())
            });
        }

        let append = status == 206 && have > 0;
        if status == 206 && content_range_start(&resp) != Some(have) {
            let _ = std::fs::remove_file(part);
            return Err(Step::Retry(
                "server resumed at the wrong offset; restarting".into(),
            ));
        }
        let mut file = if append {
            tokio::fs::OpenOptions::new().append(true).open(part).await
        } else {
            tokio::fs::File::create(part).await
        }
        .map_err(|e| Step::NextSource(format!("cannot write {}: {e}", part.display())))?;

        let mut received = if append { have } else { 0 };
        let total = resp.content_length().map(|l| l + received);
        let mut last_report = Instant::now();
        rep.send(Progress::Downloading {
            url: url.to_string(),
            received,
            total,
        });
        let mut body = resp.bytes_stream();
        while let Some(chunk) = body.next().await {
            let chunk = chunk
                .map_err(|e| Step::Retry(format!("download interrupted: {}", error_chain(&e))))?;
            file.write_all(&chunk)
                .await
                .map_err(|e| Step::NextSource(format!("cannot write {}: {e}", part.display())))?;
            received += chunk.len() as u64;
            if last_report.elapsed() >= Duration::from_millis(200) {
                last_report = Instant::now();
                rep.send(Progress::Downloading {
                    url: url.to_string(),
                    received,
                    total,
                });
            }
        }
        file.flush()
            .await
            .map_err(|e| Step::Retry(format!("cannot flush {}: {e}", part.display())))?;
        drop(file);
        rep.send(Progress::Downloading {
            url: url.to_string(),
            received,
            total,
        });
        if let Some(t) = total {
            if received != t {
                return Err(Step::Retry(format!(
                    "connection closed after {received} of {t} bytes"
                )));
            }
        }
        Ok(())
    }

    /// Check a finished part file against the registry's hash and size.
    /// A mismatch deletes the file so the retry starts fresh.
    async fn verify(
        &self,
        s: &SampleSource,
        part: &Path,
        rep: &Reporter,
    ) -> std::result::Result<(String, u64), Step> {
        rep.send(Progress::Verifying);
        let (sha, size) = hash_file_async(part.to_path_buf())
            .await
            .map_err(|e| Step::Retry(e.to_string()))?;
        if !s.sha256.is_empty() && !s.sha256.eq_ignore_ascii_case(&sha) {
            let _ = std::fs::remove_file(part);
            return Err(Step::Retry(format!(
                "SHA-256 mismatch: expected {}, got {sha}",
                s.sha256
            )));
        }
        if s.size_bytes > 0 && s.size_bytes != size {
            let _ = std::fs::remove_file(part);
            return Err(Step::Retry(format!(
                "size mismatch: expected {} bytes, got {size}",
                s.size_bytes
            )));
        }
        if !looks_like_zip(part) {
            let _ = std::fs::remove_file(part);
            return Err(Step::NextSource("downloaded file is not a ZIP".into()));
        }
        Ok((sha, size))
    }
}

/// The URLs to try, in order. With `upgrade`, each `http://` link is
/// preceded by its `https://` twin. Duplicates are dropped.
pub(crate) fn candidates(urls: &[String], upgrade: bool) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    for u in urls {
        if upgrade {
            if let Some(rest) = u.strip_prefix("http://") {
                let https = format!("https://{rest}");
                if !out.iter().any(|(x, _)| *x == https) {
                    out.push((https, true));
                }
            }
        }
        if !out.iter().any(|(x, _)| x == u) {
            out.push((u.clone(), false));
        }
    }
    out
}

fn host_key(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    Some(match u.port() {
        Some(p) => format!("{host}:{p}"),
        None => host,
    })
}

fn retry_after(resp: &reqwest::Response) -> Option<Duration> {
    resp.headers()
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(Duration::from_secs)
}

fn content_range_start(resp: &reqwest::Response) -> Option<u64> {
    // "bytes 100-199/200"
    let v = resp.headers().get(CONTENT_RANGE)?.to_str().ok()?;
    let rest = v.trim().strip_prefix("bytes ")?;
    rest.split('-').next()?.trim().parse().ok()
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(inner) = src {
        s.push_str(": ");
        s.push_str(&inner.to_string());
        src = inner.source();
    }
    s
}

fn looks_like_zip(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && (magic == *b"PK\x03\x04" || magic == *b"PK\x05\x06")
}

/// Hex SHA-256 and length of a file.
pub fn hash_file(path: &Path) -> std::io::Result<(String, u64)> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut len = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        len += n as u64;
    }
    Ok((hex::encode(h.finalize()), len))
}

async fn hash_file_async(path: PathBuf) -> Result<(String, u64)> {
    tokio::task::spawn_blocking(move || hash_file(&path).map_err(|e| FetchError::io(&path, e)))
        .await
        .map_err(|e| FetchError::Task(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_links_get_an_https_twin_first() {
        let c = candidates(
            &[
                "http://a.com/x.zip".to_string(),
                "https://b.com/x.zip".to_string(),
            ],
            true,
        );
        assert_eq!(
            c,
            vec![
                ("https://a.com/x.zip".to_string(), true),
                ("http://a.com/x.zip".to_string(), false),
                ("https://b.com/x.zip".to_string(), false),
            ]
        );
        assert_eq!(candidates(&["http://a.com/x".into()], false).len(), 1);
    }

    #[test]
    fn host_key_includes_port() {
        assert_eq!(
            host_key("http://127.0.0.1:8080/a").unwrap(),
            "127.0.0.1:8080"
        );
        assert_eq!(
            host_key("https://WWW.Example.com/a").unwrap(),
            "www.example.com"
        );
    }
}
