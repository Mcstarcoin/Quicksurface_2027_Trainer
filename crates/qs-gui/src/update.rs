//! "Is there a newer version?" check against GitHub Releases.
//!
//! The check runs on a background thread so the window never waits on the
//! network. It only reads the public "latest release" record; nothing is
//! downloaded or installed. The user follows the link to get the new MSI.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use serde::Deserialize;

/// Where releases are published.
pub const REPO: &str = "Mcstarcoin/Quicksurface_2027_Trainer";
/// Page a user can open to download the latest installer.
pub const RELEASES_PAGE: &str =
    "https://github.com/Mcstarcoin/Quicksurface_2027_Trainer/releases/latest";
/// This build's version.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// What the last check found.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    /// No check has run.
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        url: String,
    },
    /// Offline, rate-limited or no release yet. Shown quietly.
    Failed(String),
}

/// Background update check.
#[derive(Default)]
pub struct UpdateCheck {
    pub status: UpdateStatus,
    rx: Option<Receiver<UpdateStatus>>,
}

impl UpdateCheck {
    /// Start a check unless one is already running.
    pub fn start(&mut self) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.status = UpdateStatus::Checking;
        let spawned = std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let _ = tx.send(check_now());
            });
        if let Err(e) = spawned {
            self.rx = None;
            self.status = UpdateStatus::Failed(e.to_string());
        }
    }

    /// Pick up a finished check. Returns true while a check is running, so
    /// the caller can keep repainting.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.rx else {
            return false;
        };
        match rx.try_recv() {
            Ok(status) => {
                self.status = status;
                self.rx = None;
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => {
                self.status = UpdateStatus::Failed("update check stopped".into());
                self.rx = None;
                false
            }
        }
    }
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Ask GitHub for the latest release and compare it with this build.
pub fn check_now() -> UpdateStatus {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    // The OS certificate store, so proxies and antivirus TLS scanning that
    // Windows already trusts don't break the check.
    let tls = ureq::tls::TlsConfig::builder()
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    let body = agent
        .get(&url)
        .header("User-Agent", &format!("qs-trainer/{CURRENT}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().read_to_string());
    match body {
        Ok(json) => evaluate(&json, CURRENT),
        Err(ureq::Error::StatusCode(404)) => {
            UpdateStatus::Failed("no releases published yet".into())
        }
        Err(e) => UpdateStatus::Failed(e.to_string()),
    }
}

/// Decide from a GitHub "latest release" JSON body whether `current` is
/// out of date.
pub fn evaluate(json: &str, current: &str) -> UpdateStatus {
    let rel: Release = match serde_json::from_str(json) {
        Ok(r) => r,
        Err(e) => return UpdateStatus::Failed(format!("unexpected reply: {e}")),
    };
    if rel.draft || rel.prerelease {
        return UpdateStatus::UpToDate;
    }
    match (parse_version(&rel.tag_name), parse_version(current)) {
        (Some(latest), Some(cur)) if latest > cur => UpdateStatus::Available {
            version: rel.tag_name.trim_start_matches('v').to_string(),
            url: rel.html_url,
        },
        (Some(_), Some(_)) => UpdateStatus::UpToDate,
        _ => UpdateStatus::Failed(format!("can't read version {:?}", rel.tag_name)),
    }
}

/// `v1.2.3` or `1.2.3` (a `-pre` or `+build` suffix is ignored) to a
/// comparable triple.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let core = s.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://example.test/r/{tag}","draft":false,"prerelease":false,"assets":[]}}"#
        )
    }

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("0.10.0"), Some((0, 10, 0)));
        assert_eq!(parse_version("v2"), Some((2, 0, 0)));
        assert_eq!(parse_version("1.0.0-rc.1"), Some((1, 0, 0)));
        assert_eq!(parse_version("latest"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
    }

    #[test]
    fn newer_release_is_offered() {
        assert_eq!(
            evaluate(&release("v0.2.0"), "0.1.9"),
            UpdateStatus::Available {
                version: "0.2.0".into(),
                url: "https://example.test/r/v0.2.0".into()
            }
        );
        // Numeric, not string, comparison.
        assert!(matches!(
            evaluate(&release("v0.10.0"), "0.9.0"),
            UpdateStatus::Available { .. }
        ));
    }

    #[test]
    fn same_or_older_is_up_to_date() {
        assert_eq!(
            evaluate(&release("v0.1.0"), "0.1.0"),
            UpdateStatus::UpToDate
        );
        assert_eq!(
            evaluate(&release("v0.0.9"), "0.1.0"),
            UpdateStatus::UpToDate
        );
    }

    #[test]
    fn bad_replies_fail_quietly() {
        assert!(matches!(
            evaluate("not json", "0.1.0"),
            UpdateStatus::Failed(_)
        ));
        assert!(matches!(
            evaluate(&release("nightly"), "0.1.0"),
            UpdateStatus::Failed(_)
        ));
    }

    #[test]
    fn idle_check_does_not_poll() {
        let mut c = UpdateCheck::default();
        assert!(!c.poll());
        assert_eq!(c.status, UpdateStatus::Idle);
    }
}
