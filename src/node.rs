use crate::crawl::crawl_page;
use crate::crawler_state::CrawlerState;
use crate::store;
use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;

pub const MAX_IN_FLIGHT: usize = 10;

pub async fn run_node(state: Arc<CrawlerState>, concurrency: usize) -> Result<()> {
    let n = concurrency.clamp(1, MAX_IN_FLIGHT);
    tracing::info!(workers = n, "node started");
    let mut handles = Vec::new();
    for id in 0..n {
        let state = Arc::clone(&state);
        handles.push(tokio::spawn(async move { worker(state, id).await }));
    }
    for handle in handles {
        handle.await??;
    }
    Ok(())
}
async fn worker(state: Arc<CrawlerState>, id: usize) -> Result<()> {
    let mut con = state.redis.clone();
    let mut rr = id;
    loop {
        match store::next_work(&mut con, &mut rr).await? {
            Some((job, url)) => {
                if let Err(error) = crawl_page(&state, &job, &url).await {
                    tracing::warn!(%error, %url, "crawl failed");
                }
            }
            None => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}
