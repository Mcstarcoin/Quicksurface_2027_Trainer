//! Crawl the QUICKSURFACE tutorials hub slowly and report what differs from
//! `content/`. Run it from a computer that can reach quicksurface.com:
//!
//! ```text
//! cargo run -p sync-catalog -- --content content --out sync-report.md
//! ```

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Parser;
use sync_catalog::{
    diff, lesson_url, load_content, markdown_report, parse_hub, parse_lesson_page, SitePage,
    DEFAULT_HUB, LIMIT_PAGE_MARKER,
};

#[derive(Parser)]
#[command(
    name = "sync-catalog",
    about = "Report new or changed QUICKSURFACE tutorials and sample links"
)]
struct Args {
    /// The tutorials hub page.
    #[arg(long, default_value = DEFAULT_HUB)]
    hub: String,
    /// The repository's content folder.
    #[arg(long, default_value = "content")]
    content: PathBuf,
    /// Seconds between two page requests.
    #[arg(long, default_value_t = 3.0)]
    delay: f64,
    /// Seconds to wait after a "Limit Is Reached" page (doubles each time).
    #[arg(long, default_value_t = 15.0)]
    limit_pause: f64,
    /// Check only the first N lessons (for a quick try).
    #[arg(long)]
    max_pages: Option<usize>,
    /// Write the Markdown report here (default: print it).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Also write the changes as JSON.
    #[arg(long)]
    json: Option<PathBuf>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    match run(args).await {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Polite {
    client: reqwest::Client,
    delay: Duration,
    limit_pause: Duration,
    first: bool,
}

impl Polite {
    /// GET a page, at most one request per `delay`, backing off up to four
    /// times when the site throttles us.
    async fn get(&mut self, url: &str) -> Result<String, String> {
        let mut pause = self.limit_pause;
        for attempt in 0..5 {
            if !self.first {
                tokio::time::sleep(self.delay).await;
            }
            self.first = false;
            let res = self.client.get(url).send().await;
            let throttled = match res {
                Ok(r) if r.status().is_success() => {
                    let body = r.text().await.map_err(|e| e.to_string())?;
                    if !body.contains(LIMIT_PAGE_MARKER) {
                        return Ok(body);
                    }
                    true
                }
                Ok(r) if matches!(r.status().as_u16(), 429 | 503) => true,
                Ok(r) => return Err(format!("HTTP {}", r.status().as_u16())),
                Err(e) if attempt < 4 => {
                    eprintln!("  {url}: {e}; trying again");
                    false
                }
                Err(e) => return Err(e.to_string()),
            };
            if throttled {
                eprintln!("  the site is rate limiting; pausing {}s", pause.as_secs());
                tokio::time::sleep(pause).await;
                pause *= 2;
            }
        }
        Err("still rate limited after 5 tries".into())
    }
}

async fn run(args: Args) -> Result<ExitCode, String> {
    let local = load_content(&args.content)?;
    let client = reqwest::Client::builder()
        .user_agent(concat!(
            "qs-trainer-sync-catalog/",
            env!("CARGO_PKG_VERSION")
        ))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let mut http = Polite {
        client,
        delay: Duration::from_secs_f64(args.delay.max(0.0)),
        limit_pause: Duration::from_secs_f64(args.limit_pause.max(0.0)),
        first: true,
    };

    eprintln!("Reading the hub {}", args.hub);
    let hub_html = http.get(&args.hub).await?;
    let mut slugs = parse_hub(&hub_html);
    if slugs.is_empty() {
        return Err("found no lesson links on the hub page; has the site changed?".into());
    }
    let full_hub = slugs.clone();
    if let Some(n) = args.max_pages {
        slugs.truncate(n);
    }
    eprintln!(
        "{} lessons linked; checking {} (one page every {}s)",
        full_hub.len(),
        slugs.len(),
        args.delay
    );

    let mut pages: Vec<SitePage> = Vec::new();
    let mut failed = Vec::new();
    for (i, slug) in slugs.iter().enumerate() {
        eprintln!("[{}/{}] {slug}", i + 1, slugs.len());
        match http.get(&lesson_url(&args.hub, slug)).await {
            Ok(html) => pages.push(parse_lesson_page(slug, &html)),
            Err(e) => failed.push((slug.clone(), e)),
        }
    }

    // With --max-pages, "missing on site" is still judged against the whole hub.
    let changes = diff(&full_hub, &pages, &failed, &local);
    let report = markdown_report(&args.hub, pages.len(), &changes);
    match &args.out {
        Some(p) => {
            std::fs::write(p, &report).map_err(|e| format!("{}: {e}", p.display()))?;
            eprintln!("Wrote {}", p.display());
        }
        None => print!("{report}"),
    }
    if let Some(p) = &args.json {
        let body = serde_json::to_string_pretty(&changes).map_err(|e| e.to_string())?;
        std::fs::write(p, body).map_err(|e| format!("{}: {e}", p.display()))?;
        eprintln!("Wrote {}", p.display());
    }
    eprintln!("{} difference(s)", changes.len());
    Ok(ExitCode::SUCCESS)
}
