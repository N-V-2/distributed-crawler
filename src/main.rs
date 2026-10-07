use std::sync::atomic::{AtomicUsize, Ordering};
mod crawl;
mod crawler_state;
use anyhow::Result;
use std::sync::Arc;
use url::Url;
use crate::crawler_state::CrawlerState;
use crate::crawl::crawl_page;


#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let seed = "http://localhost:8000/";
    let state = Arc::new(CrawlerState::new(seed.to_string()));
    let (link_tx, link_rx) = async_channel::bounded::<Url>(10_000);
    let in_flight = Arc::new(AtomicUsize::new(0));

    //Seed URLs
    //for seed in ["http://localhost:8000/"]{       
        let url = Url::parse(seed)?;
        if state.visited.insert(url.to_string()) {
            in_flight.fetch_add(1, Ordering::SeqCst);
            link_tx.send(url).await?;
        }
    //}

    //Spawn workers that compete for URLs from the shared channel
    let mut handles = Vec::new();
    for _ in 0..10 { // parallel within node. Each node crawl several pages concurrently using
                     // tikio. Keep atmose 10 requests in flight per node
        let state = Arc::clone(&state);
        let rx = link_rx.clone();
        let tx = link_tx.clone();
        let counter = Arc::clone(&in_flight);

        handles.push(tokio::spawn(async move {
            while let Ok(url) = rx.recv().await {
                if let Err(error) = crawl_page(
                    Arc::clone(&state),
                    url,
                    tx.clone(),
                    Arc::clone(&counter),
                )
                .await
                {
                    tracing::warn!(%error, "crawl failed");
                }
                if counter.fetch_sub(1,Ordering::SeqCst) == 1 {
                    tx.close();
                }
            }
        }));
    }
    drop(link_tx); //Drop the original senderl worker clones stay alive until the counter reaches
                   //zero
    for handle in handles {
        handle.await?;
    }

    println!("files: {}  extensions: {}  words: ",
              state.num_files.load(Ordering::SeqCst),
              state.ext_counts.len()
            );
    for entry in state.ext_counts.iter() {
        println!("{} {}  ", entry.key(), entry.value());
    }
    Ok(())
}
