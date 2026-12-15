//! Stand-in for `qs-fetch`. It does not touch the network: each requested
//! sample "downloads" over a few seconds and then gets a folder containing a
//! note, so the window's download states can be built and tested.
//!
//! A folder that already holds files counts as ready, so real samples copied
//! into the data folder by hand show up as downloaded.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::backend::{DownloadState, Downloader};

pub struct StubDownloader {
    root: PathBuf,
    duration: Duration,
    started: HashMap<String, Instant>,
    done: HashMap<String, DownloadState>,
    /// Ids that are queued behind another download (one at a time, like the
    /// real rate-limited queue).
    queue: Vec<String>,
}

impl StubDownloader {
    pub fn new(samples_root: PathBuf, duration: Duration) -> Self {
        Self {
            root: samples_root,
            duration,
            started: HashMap::new(),
            done: HashMap::new(),
            queue: Vec::new(),
        }
    }

    fn folder_has_files(&self, id: &str) -> bool {
        fs::read_dir(self.folder(id))
            .map(|mut d| d.next().is_some())
            .unwrap_or(false)
    }

    fn finish(&mut self, id: &str) -> DownloadState {
        let folder = self.folder(id);
        let res = fs::create_dir_all(&folder).and_then(|_| {
            fs::write(
                folder.join("STUB-README.txt"),
                format!(
                    "Placeholder for sample '{id}'.\n\
                     The real downloader (qs-fetch) will unzip the official files here.\n"
                ),
            )
        });
        match res {
            Ok(()) => DownloadState::Ready { folder },
            Err(e) => DownloadState::Failed {
                error: e.to_string(),
            },
        }
    }
}

impl Downloader for StubDownloader {
    fn ensure(&mut self, sample_id: &str) {
        if self.done.contains_key(sample_id)
            || self.started.contains_key(sample_id)
            || self.queue.iter().any(|q| q == sample_id)
        {
            return;
        }
        if self.folder_has_files(sample_id) {
            self.done.insert(
                sample_id.to_string(),
                DownloadState::Ready {
                    folder: self.folder(sample_id),
                },
            );
            return;
        }
        if self.started.is_empty() {
            self.started.insert(sample_id.to_string(), Instant::now());
        } else {
            self.queue.push(sample_id.to_string());
        }
    }

    fn state(&self, sample_id: &str) -> DownloadState {
        if let Some(s) = self.done.get(sample_id) {
            return s.clone();
        }
        if let Some(t) = self.started.get(sample_id) {
            let f = t.elapsed().as_secs_f32() / self.duration.as_secs_f32().max(0.001);
            return DownloadState::Downloading {
                fraction: f.min(0.99),
            };
        }
        if self.queue.iter().any(|q| q == sample_id) {
            return DownloadState::Queued;
        }
        if self.folder_has_files(sample_id) {
            return DownloadState::Ready {
                folder: self.folder(sample_id),
            };
        }
        DownloadState::NotStarted
    }

    fn folder(&self, sample_id: &str) -> PathBuf {
        self.root.join(sample_id)
    }

    fn tick(&mut self) -> bool {
        let finished: Vec<String> = self
            .started
            .iter()
            .filter(|(_, t)| t.elapsed() >= self.duration)
            .map(|(id, _)| id.clone())
            .collect();
        for id in finished {
            self.started.remove(&id);
            let s = self.finish(&id);
            self.done.insert(id, s);
        }
        if self.started.is_empty() && !self.queue.is_empty() {
            let next = self.queue.remove(0);
            self.started.insert(next, Instant::now());
        }
        !self.started.is_empty() || !self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_runs_one_at_a_time_and_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let mut d = StubDownloader::new(dir.path().to_path_buf(), Duration::from_millis(5));
        assert_eq!(d.state("a"), DownloadState::NotStarted);
        d.ensure("a");
        d.ensure("b");
        d.ensure("a");
        assert!(matches!(d.state("a"), DownloadState::Downloading { .. }));
        assert_eq!(d.state("b"), DownloadState::Queued);
        for _ in 0..200 {
            if !d.tick() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(d.state("a").is_ready());
        assert!(d.state("b").is_ready());
        assert!(d.folder("a").join("STUB-README.txt").exists());
    }

    #[test]
    fn existing_folder_counts_as_ready() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("x")).unwrap();
        fs::write(dir.path().join("x/part.stl"), b"solid").unwrap();
        let mut d = StubDownloader::new(dir.path().to_path_buf(), Duration::from_secs(60));
        assert!(d.state("x").is_ready());
        d.ensure("x");
        assert!(d.state("x").is_ready());
    }
}
