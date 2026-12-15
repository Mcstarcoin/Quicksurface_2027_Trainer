//! Adapter from `qs-fetch` to the window's [`Downloader`].
//!
//! The fetcher is async; the window is not. A small tokio runtime runs each
//! `Fetcher::ensure` stream in the background and writes the latest state
//! into a shared map that the window reads every frame.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use qs_fetch::{FetchConfig, Fetcher, Progress, SampleSource};

use crate::backend::{DownloadState, Downloader};

type States = Arc<Mutex<HashMap<String, DownloadState>>>;

pub struct FetchDownloader {
    runtime: tokio::runtime::Runtime,
    fetcher: Fetcher,
    states: States,
    repaint: Option<egui::Context>,
}

impl FetchDownloader {
    /// Build a downloader for the catalog's samples, storing them under
    /// `<data_dir>/samples/<id>/`.
    pub fn new(
        data_dir: PathBuf,
        catalog: &qs_catalog::Catalog,
        offline: bool,
    ) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("qs-fetch")
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let samples: Vec<SampleSource> = catalog
            .samples()
            .iter()
            .map(|s| SampleSource {
                id: s.id.clone(),
                urls: s.urls.clone(),
                sha256: s.sha256.clone(),
                size_bytes: s.size_bytes,
            })
            .collect();
        let mut config = FetchConfig::new(data_dir);
        config.offline = offline;
        let fetcher = {
            let _guard = runtime.enter();
            Fetcher::new(config, samples).map_err(|e| e.to_string())?
        };

        // Samples already downloaded on an earlier run show as ready.
        let mut ready = HashMap::new();
        for id in fetcher.sample_ids().to_vec() {
            if runtime.block_on(fetcher.is_ready(&id)) {
                let folder = fetcher.sample_dir(&id);
                ready.insert(id, DownloadState::Ready { folder });
            }
        }

        Ok(Self {
            runtime,
            fetcher,
            states: Arc::new(Mutex::new(ready)),
            repaint: None,
        })
    }

    /// Wake the window when a download changes state.
    pub fn with_repaint(mut self, ctx: egui::Context) -> Self {
        self.repaint = Some(ctx);
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, DownloadState>> {
        self.states.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The window's state after one fetcher event. `last` is the previous state,
/// used to keep the bar where it was while the fetcher waits or retries.
pub fn map_progress(p: &Progress, last: Option<&DownloadState>) -> DownloadState {
    let held = match last {
        Some(DownloadState::Downloading { fraction }) => *fraction,
        _ => 0.0,
    };
    match p {
        Progress::Queued | Progress::RateLimited { .. } => {
            if held > 0.0 {
                DownloadState::Downloading { fraction: held }
            } else {
                DownloadState::Queued
            }
        }
        Progress::Cached => DownloadState::Downloading { fraction: 0.99 },
        Progress::Connecting { .. } | Progress::Retrying { .. } | Progress::FallingBack { .. } => {
            DownloadState::Downloading { fraction: held }
        }
        Progress::Downloading {
            received, total, ..
        } => {
            let fraction = match total {
                Some(t) if *t > 0 => (*received as f32 / *t as f32).clamp(0.0, 0.95),
                // Unknown size: creep forward so the bar still moves.
                _ => (held + 0.01).min(0.9),
            };
            DownloadState::Downloading { fraction }
        }
        Progress::Verifying => DownloadState::Downloading { fraction: 0.96 },
        Progress::Unzipping => DownloadState::Downloading { fraction: 0.98 },
        Progress::Done { dir } => DownloadState::Ready {
            folder: dir.clone(),
        },
        Progress::Failed { message } => DownloadState::Failed {
            error: message.clone(),
        },
    }
}

impl Downloader for FetchDownloader {
    fn ensure(&mut self, sample_id: &str) {
        {
            let mut states = self.lock();
            match states.get(sample_id) {
                Some(DownloadState::Ready { .. })
                | Some(DownloadState::Queued)
                | Some(DownloadState::Downloading { .. }) => return,
                _ => {}
            }
            states.insert(sample_id.to_string(), DownloadState::Queued);
        }
        let fetcher = self.fetcher.clone();
        let states = Arc::clone(&self.states);
        let repaint = self.repaint.clone();
        let id = sample_id.to_string();
        self.runtime.spawn(async move {
            let mut events = fetcher.ensure(&id);
            while let Some(p) = events.next().await {
                {
                    let mut s = states.lock().unwrap_or_else(|e| e.into_inner());
                    let next = map_progress(&p, s.get(&id));
                    s.insert(id.clone(), next);
                }
                if let Some(ctx) = &repaint {
                    ctx.request_repaint();
                }
            }
        });
    }

    fn state(&self, sample_id: &str) -> DownloadState {
        self.lock()
            .get(sample_id)
            .cloned()
            .unwrap_or(DownloadState::NotStarted)
    }

    fn folder(&self, sample_id: &str) -> PathBuf {
        self.fetcher.sample_dir(sample_id)
    }

    fn tick(&mut self) -> bool {
        self.lock()
            .values()
            .any(|s| matches!(s, DownloadState::Queued | DownloadState::Downloading { .. }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn progress_maps_to_window_states() {
        let d = |received, total| Progress::Downloading {
            url: "u".into(),
            received,
            total,
        };
        assert_eq!(map_progress(&Progress::Queued, None), DownloadState::Queued);
        assert_eq!(
            map_progress(&d(50, Some(100)), None),
            DownloadState::Downloading { fraction: 0.5 }
        );
        let half = DownloadState::Downloading { fraction: 0.5 };
        // Waiting or retrying keeps the bar where it was.
        assert_eq!(
            map_progress(
                &Progress::Retrying {
                    attempt: 1,
                    wait: Duration::from_secs(1),
                    reason: "x".into()
                },
                Some(&half)
            ),
            half
        );
        assert_eq!(
            map_progress(
                &Progress::RateLimited {
                    host: "h".into(),
                    wait: Duration::from_secs(2)
                },
                Some(&half)
            ),
            half
        );
        assert!(map_progress(
            &Progress::Done {
                dir: "/tmp/x".into()
            },
            None
        )
        .is_ready());
        assert_eq!(
            map_progress(
                &Progress::Failed {
                    message: "nope".into()
                },
                None
            ),
            DownloadState::Failed {
                error: "nope".into()
            }
        );
    }

    #[test]
    fn offline_download_of_missing_sample_fails_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let cat = qs_catalog::Catalog::load_embedded().unwrap();
        let mut d = FetchDownloader::new(dir.path().to_path_buf(), &cat, true).unwrap();
        let id = cat.samples()[0].id.clone();
        assert_eq!(d.state(&id), DownloadState::NotStarted);
        assert!(d.folder(&id).starts_with(dir.path()));
        d.ensure(&id);
        let start = Instant::now();
        while d.tick() && start.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            matches!(d.state(&id), DownloadState::Failed { .. }),
            "{:?}",
            d.state(&id)
        );
        // A retry is allowed after a failure.
        d.ensure(&id);
        assert_ne!(d.state(&id), DownloadState::NotStarted);
    }
}
