//! End-to-end tests against a local mock server (the real sample hosts are
//! not reachable from CI).

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use qs_fetch::{hash_file, FetchConfig, Fetcher, Progress, SampleSource};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in files {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }
    buf.into_inner()
}

fn part_zip() -> Vec<u8> {
    // Big enough that resuming from the middle means something.
    let mesh: Vec<u8> = (0..20_000u32).flat_map(|i| i.to_le_bytes()).collect();
    zip_bytes(&[("part/mesh.stl", &mesh), ("part/readme.txt", b"hello")])
}

fn sha_of(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("f");
    std::fs::write(&p, bytes).unwrap();
    hash_file(&p).unwrap().0
}

fn config(data: &Path) -> FetchConfig {
    let mut c = FetchConfig::new(data);
    c.min_host_interval = Duration::from_millis(20);
    c.retry_base = Duration::from_millis(10);
    c.limit_backoff = Duration::from_millis(30);
    c.max_backoff = Duration::from_secs(1);
    c.use_system_proxy = false;
    c.connect_timeout = Duration::from_secs(5);
    // The mock server speaks plain http; the upgrade has its own test.
    c.upgrade_http = false;
    c
}

fn sample(id: &str, urls: &[String]) -> SampleSource {
    SampleSource {
        id: id.to_string(),
        urls: urls.to_vec(),
        sha256: String::new(),
        size_bytes: 0,
    }
}

fn zip_response(bytes: &[u8]) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "application/zip")
        .set_body_bytes(bytes.to_vec())
}

async fn collect(fetcher: &Fetcher, id: &str) -> Vec<Progress> {
    fetcher.ensure(id).collect().await
}

#[tokio::test]
async fn downloads_unzips_and_records_hash() {
    let server = MockServer::start().await;
    let bytes = part_zip();
    Mock::given(method("GET"))
        .and(path("/samples/part.zip"))
        .respond_with(zip_response(&bytes))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let url = format!("{}/samples/part.zip", server.uri());
    let f = Fetcher::new(config(data.path()), vec![sample("part", &[url])]).unwrap();

    let events = collect(&f, "part").await;
    let Some(Progress::Done { dir }) = events.last() else {
        panic!("expected Done, got {events:?}");
    };
    assert_eq!(dir, &data.path().join("samples").join("part"));
    assert_eq!(
        std::fs::read(dir.join("part").join("readme.txt")).unwrap(),
        b"hello"
    );
    assert!(events.contains(&Progress::Verifying));
    assert!(events.contains(&Progress::Unzipping));
    assert!(f.is_ready("part").await);

    let entry = f.index().await.samples["part"].clone();
    assert_eq!(entry.sha256, sha_of(&bytes));
    assert_eq!(entry.size_bytes, bytes.len() as u64);
    assert!(entry.unzipped);
    // The index is on disk too.
    let on_disk = std::fs::read_to_string(data.path().join("cache/index.json")).unwrap();
    assert!(on_disk.contains(&entry.sha256));

    // A second call is served from disk, without a request (expect(1) above).
    let again = collect(&f, "part").await;
    assert_eq!(again.first(), Some(&Progress::Cached));
    // So is a fresh fetcher reading the same data folder.
    let f2 = Fetcher::new(
        config(data.path()),
        vec![sample(
            "part",
            &[format!("{}/samples/part.zip", server.uri())],
        )],
    )
    .unwrap();
    assert!(f2.is_ready("part").await);
}

#[tokio::test]
async fn shared_sample_is_downloaded_once() {
    let server = MockServer::start().await;
    Mock::given(path("/radio.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample(
            "radio_panel",
            &[format!("{}/radio.zip", server.uri())],
        )],
    )
    .unwrap();
    // Two lessons open at once, both needing radio_panel.
    let (a, b) = tokio::join!(f.ensure_wait("radio_panel"), f.ensure_wait("radio_panel"));
    assert_eq!(a.unwrap(), b.unwrap());
}

#[tokio::test]
async fn resumes_a_partial_download_with_range() {
    let server = MockServer::start().await;
    let bytes = part_zip();
    let half = bytes.len() / 2;
    Mock::given(path("/p.zip"))
        .and(header("range", format!("bytes={half}-").as_str()))
        .respond_with(
            ResponseTemplate::new(206)
                .insert_header("content-type", "application/zip")
                .insert_header(
                    "content-range",
                    format!("bytes {half}-{}/{}", bytes.len() - 1, bytes.len()).as_str(),
                )
                .set_body_bytes(bytes[half..].to_vec()),
        )
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let part = data.path().join("cache/partial/p.zip.part");
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    std::fs::write(&part, &bytes[..half]).unwrap();

    let mut s = sample("p", &[format!("{}/p.zip", server.uri())]);
    s.sha256 = sha_of(&bytes);
    let f = Fetcher::new(config(data.path()), vec![s]).unwrap();
    let events = collect(&f, "p").await;
    assert!(
        matches!(events.last(), Some(Progress::Done { .. })),
        "{events:?}"
    );
    // The first progress report already counts the resumed bytes.
    assert!(events.iter().any(|e| matches!(
        e,
        Progress::Downloading { received, .. } if *received == half as u64
    )));
    assert!(!part.exists(), "part file is moved into the cache");
}

#[tokio::test]
async fn restarts_when_the_server_ignores_range() {
    let server = MockServer::start().await;
    let bytes = part_zip();
    Mock::given(path("/p.zip"))
        .respond_with(zip_response(&bytes))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let part = data.path().join("cache/partial/p.zip.part");
    std::fs::create_dir_all(part.parent().unwrap()).unwrap();
    std::fs::write(&part, b"stale bytes from some older file").unwrap();

    let mut s = sample("p", &[format!("{}/p.zip", server.uri())]);
    s.sha256 = sha_of(&bytes);
    let f = Fetcher::new(config(data.path()), vec![s]).unwrap();
    f.ensure_wait("p").await.unwrap();
}

#[tokio::test]
async fn retries_server_errors_with_backoff() {
    let server = MockServer::start().await;
    Mock::given(path("/flaky.zip"))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(2)
        .with_priority(1)
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(path("/flaky.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample("flaky", &[format!("{}/flaky.zip", server.uri())])],
    )
    .unwrap();
    let events = collect(&f, "flaky").await;
    let retries: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Progress::Retrying { attempt, wait, .. } => Some((*attempt, *wait)),
            _ => None,
        })
        .collect();
    assert_eq!(
        retries,
        vec![
            (1, Duration::from_millis(10)),
            (2, Duration::from_millis(20))
        ]
    );
    assert!(matches!(events.last(), Some(Progress::Done { .. })));
}

#[tokio::test]
async fn gives_up_after_four_retries() {
    let server = MockServer::start().await;
    Mock::given(path("/down.zip"))
        .respond_with(ResponseTemplate::new(502))
        .expect(5)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample("down", &[format!("{}/down.zip", server.uri())])],
    )
    .unwrap();
    let err = f.ensure_wait("down").await.unwrap_err().to_string();
    assert!(err.contains("gave up after 5 attempts"), "{err}");
    assert!(err.contains("HTTP 502"), "{err}");
}

#[tokio::test]
async fn backs_off_on_limit_is_reached_page() {
    let server = MockServer::start().await;
    Mock::given(path("/l.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            "<html><body><h1>Limit Is Reached</h1></body></html>",
            "text/html; charset=UTF-8",
        ))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(path("/l.zip"))
        .respond_with(zip_response(&part_zip()))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let mut cfg = config(data.path());
    cfg.limit_backoff = Duration::from_millis(150);
    let f = Fetcher::new(cfg, vec![sample("l", &[format!("{}/l.zip", server.uri())])]).unwrap();
    let start = Instant::now();
    let events = collect(&f, "l").await;
    assert!(events.iter().any(|e| matches!(
        e,
        Progress::Retrying { reason, wait, .. }
            if reason.contains("Limit Is Reached") && *wait == Duration::from_millis(150)
    )));
    // The pause is enforced through the host limiter.
    assert!(events
        .iter()
        .any(|e| matches!(e, Progress::RateLimited { .. })));
    assert!(start.elapsed() >= Duration::from_millis(140));
    assert!(matches!(events.last(), Some(Progress::Done { .. })));
}

#[tokio::test]
async fn honours_retry_after_on_429() {
    let server = MockServer::start().await;
    Mock::given(path("/t.zip"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "1"))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(path("/t.zip"))
        .respond_with(zip_response(&part_zip()))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample("t", &[format!("{}/t.zip", server.uri())])],
    )
    .unwrap();
    let start = Instant::now();
    let events = collect(&f, "t").await;
    assert!(events.iter().any(|e| matches!(
        e,
        Progress::Retrying { wait, .. } if *wait == Duration::from_secs(1)
    )));
    assert!(start.elapsed() >= Duration::from_millis(950));
    assert!(matches!(events.last(), Some(Progress::Done { .. })));
}

#[tokio::test]
async fn falls_back_to_the_next_url() {
    let server = MockServer::start().await;
    Mock::given(path("/gone.zip"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/page.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("<html>Not here</html>", "text/html"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/mirror.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let urls = [
        format!("{}/gone.zip", server.uri()),
        format!("{}/page.zip", server.uri()),
        format!("{}/mirror.zip", server.uri()),
    ];
    let f = Fetcher::new(config(data.path()), vec![sample("m", &urls)]).unwrap();
    let events = collect(&f, "m").await;
    let fallbacks: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Progress::FallingBack { reason, .. } => Some(reason.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(fallbacks.len(), 2, "{events:?}");
    assert!(fallbacks[0].contains("404"));
    assert!(fallbacks[1].contains("web page"));
    assert_eq!(f.index().await.samples["m"].url, urls[2]);
}

#[tokio::test]
async fn upgrades_http_to_https_and_falls_back() {
    // The mock server only speaks plain http, so the https try fails to
    // connect and the original http link is used.
    let server = MockServer::start().await;
    Mock::given(path("/u.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let http = format!("{}/u.zip", server.uri());
    assert!(http.starts_with("http://"));
    let mut cfg = config(data.path());
    cfg.upgrade_http = true;
    let f = Fetcher::new(cfg, vec![sample("u", std::slice::from_ref(&http))]).unwrap();
    let events = collect(&f, "u").await;
    let https = http.replacen("http://", "https://", 1);
    assert!(events.contains(&Progress::Connecting { url: https.clone() }));
    assert!(events
        .iter()
        .any(|e| matches!(e, Progress::FallingBack { from, .. } if *from == https)));
    // No retries are spent on the https try.
    assert!(!events
        .iter()
        .any(|e| matches!(e, Progress::Retrying { .. })));
    assert!(matches!(events.last(), Some(Progress::Done { .. })));
    assert_eq!(f.index().await.samples["u"].url, http);
}

#[tokio::test]
async fn bad_hash_is_retried_then_fails() {
    let server = MockServer::start().await;
    Mock::given(path("/h.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(5)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let mut s = sample("h", &[format!("{}/h.zip", server.uri())]);
    s.sha256 = "0".repeat(64);
    let f = Fetcher::new(config(data.path()), vec![s]).unwrap();
    let err = f.ensure_wait("h").await.unwrap_err().to_string();
    assert!(err.contains("SHA-256 mismatch"), "{err}");
    assert!(!data.path().join("samples/h").exists());
    assert!(!data.path().join("cache/zips/h.zip").exists());
    assert!(!data.path().join("cache/partial/h.zip.part").exists());
}

#[tokio::test]
async fn refuses_zip_slip() {
    let server = MockServer::start().await;
    let evil = zip_bytes(&[("ok.txt", b"fine"), ("../../evil.txt", b"gotcha")]);
    Mock::given(path("/evil.zip"))
        .respond_with(zip_response(&evil))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample("evil", &[format!("{}/evil.zip", server.uri())])],
    )
    .unwrap();
    let err = f.ensure_wait("evil").await.unwrap_err().to_string();
    assert!(err.contains("unsafe path"), "{err}");
    assert!(!data.path().join("evil.txt").exists());
    assert!(!data.path().join("samples/evil").exists());
    assert!(!data.path().join("samples/.evil.partial").exists());
    assert!(!f.is_ready("evil").await);
}

#[tokio::test]
async fn spaces_requests_to_one_host() {
    #[derive(Clone)]
    struct Stamp(Arc<Mutex<Vec<Instant>>>, Vec<u8>);
    impl Respond for Stamp {
        fn respond(&self, _: &Request) -> ResponseTemplate {
            self.0.lock().unwrap().push(Instant::now());
            zip_response(&self.1)
        }
    }
    let server = MockServer::start().await;
    let stamps = Arc::new(Mutex::new(Vec::new()));
    Mock::given(method("GET"))
        .respond_with(Stamp(stamps.clone(), part_zip()))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let mut cfg = config(data.path());
    cfg.min_host_interval = Duration::from_millis(300);
    cfg.max_parallel = 3;
    let samples: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|id| sample(id, &[format!("{}/{id}.zip", server.uri())]))
        .collect();
    let f = Fetcher::new(cfg, samples).unwrap();
    let (a, b, c) = tokio::join!(f.ensure_wait("a"), f.ensure_wait("b"), f.ensure_wait("c"));
    a.unwrap();
    b.unwrap();
    c.unwrap();
    let mut t = stamps.lock().unwrap().clone();
    t.sort();
    assert_eq!(t.len(), 3);
    // Stamps are taken when the server sees each request, so they carry
    // client-side jitter (the first request also opens the connection, and
    // Windows timers are coarse). Without the limiter all three arrive
    // within a few milliseconds of each other.
    for w in t.windows(2) {
        let gap = w[1] - w[0];
        assert!(gap >= Duration::from_millis(200), "gap {gap:?}");
    }
    assert!(t[2] - t[0] >= Duration::from_millis(500));
}

#[tokio::test]
async fn offline_mode_uses_only_what_is_on_disk() {
    let server = MockServer::start().await;
    Mock::given(path("/o.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(1)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let samples = vec![
        sample("o", &[format!("{}/o.zip", server.uri())]),
        sample("never", &[format!("{}/never.zip", server.uri())]),
    ];
    let mut cfg = config(data.path());
    cfg.offline = true;
    let offline = Fetcher::new(cfg.clone(), samples.clone()).unwrap();
    let err = offline.ensure_wait("o").await.unwrap_err().to_string();
    assert!(err.contains("offline"), "{err}");

    let online = Fetcher::new(config(data.path()), samples.clone()).unwrap();
    online.ensure_wait("o").await.unwrap();

    let offline = Fetcher::new(cfg, samples).unwrap();
    offline.ensure_wait("o").await.unwrap();
    // Even when the unpacked folder was deleted: the cached ZIP is reused.
    std::fs::remove_dir_all(data.path().join("samples/o")).unwrap();
    offline.ensure_wait("o").await.unwrap();
    assert!(data.path().join("samples/o/part/readme.txt").exists());
    assert!(offline.ensure_wait("never").await.is_err());
}

#[tokio::test]
async fn corrupt_cached_zip_is_downloaded_again() {
    let server = MockServer::start().await;
    Mock::given(path("/c.zip"))
        .respond_with(zip_response(&part_zip()))
        .expect(2)
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample("c", &[format!("{}/c.zip", server.uri())])],
    )
    .unwrap();
    f.ensure_wait("c").await.unwrap();
    std::fs::remove_dir_all(data.path().join("samples/c")).unwrap();
    std::fs::write(data.path().join("cache/zips/c.zip"), b"PK\x03\x04 broken").unwrap();
    assert!(!f.is_ready("c").await);
    f.ensure_wait("c").await.unwrap();
    assert!(f.is_ready("c").await);
}

#[tokio::test]
async fn unknown_sample_fails_cleanly() {
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(config(data.path()), vec![]).unwrap();
    let events = collect(&f, "nope").await;
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0], Progress::Failed { message } if message.contains("nope")));
}

#[tokio::test]
async fn ensure_with_reports_every_event() {
    let server = MockServer::start().await;
    Mock::given(path("/w.zip"))
        .respond_with(zip_response(&part_zip()))
        .mount(&server)
        .await;
    let data = tempfile::tempdir().unwrap();
    let f = Fetcher::new(
        config(data.path()),
        vec![sample("w", &[format!("{}/w.zip", server.uri())])],
    )
    .unwrap();
    let mut seen = Vec::new();
    let dir = f.ensure_with("w", |p| seen.push(p)).await.unwrap();
    assert!(dir.ends_with("w"));
    assert!(seen.contains(&Progress::Unzipping));
}
