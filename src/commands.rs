use crate::{crawler_state::CrawlerState, node, store, url_rules};
use anyhow::{Result, bail};
use std::sync::Arc;
use std::time::Duration;
use url::Url;
pub async fn start_node(redis: &str, concurrency: usize) -> Result<()> {
    tracing_subscriber::fmt::init();
    let state = Arc::new(CrawlerState::new(redis).await?);
    node::run_node(state, concurrency).await
}

pub async fn submit(redis: &str, urls: Vec<String>) -> Result<()> {
    let mut con = store::connect(redis).await?;
    for raw in urls {
        let parsed = Url::parse(&raw)?;
        let Some(u) = url_rules::canon(parsed) else {
            bail!("{raw}: only http(s) URLs are supported");
        };
        let (id, created) = store::submit(&mut con, u.as_str()).await?;
        let note = if created {
            ""
        } else {
            "   (already submitted)"
        };
        println!("job {id}  {u}{note}");
    }
    Ok(())
}

pub async fn status(redis: &str, job: &str, follow: bool) -> Result<()> {
    let mut con = store::connect(redis).await?;
    let mut last = String::new();
    loop {
        let Some(p) = store::progress(&mut con, &job).await? else {
            bail!("no such job: {job}");
        };
        let line = format!(
            "crawled {:<7} frontier {:<7} in flight {:<3} files {:<7} broken {:<5} {}",
            p.crawled,
            p.frontier,
            p.inflight,
            p.files,
            p.broken,
            if p.done { "done" } else { "running" }
        );
        if !follow || line != last {
            println!("{line}");
            last = line;
        }
        if !follow || p.done {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}
pub async fn stats(redis: &str, job: &str) -> Result<()> {
    let mut con = store::connect(redis).await?;
    let Some(p) = store::progress(&mut con, &job).await? else {
        bail!("no such job: {job}");
    };
    if !p.done {
        println!("job is not done yet");
        std::process::exit(1);
    }
    let s = store::stats(&mut con, &job).await?;
    println!(
        "files: {}  extensions: {}  words: {}",
        s.num_files, s.num_exts, s.total_word_count
    );
    let mut exts: Vec<_> = s.ext_counts.iter().collect();
    exts.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let line: Vec<String> = exts.iter().map(|(e, n)| format!("{e} {n}")).collect();
    println!("  {}", line.join("   "));
    Ok(())
}
