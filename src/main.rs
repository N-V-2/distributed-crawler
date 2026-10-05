use std::sync::atomic::{AtomicUsize, Ordering};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    let state = Arc::new(CrawlerState::new(50));
    let (link_tx, link_rx) = async_channel::bounded::<Url>(10_000);
    let in_flight = Arc::new(AtomicUsize::new(o));

    //Seed URLs
    for seed in ["https://example.com"]{
        let url = Url::parse(seed)?;
        if state.visited.insert(url.to_string()) {
            in_flight.fetch_add(1, Ordering::SeqCst);
            link_tx.send(url).await?;
        }
    }

    //Spawn workers that compete for URLs from the shared channel
    let mut handles = Vec::new();
    for _ in 0..100 {
        let state = Arc::clone(&state);
        let rx = link_rx.clone();
        let tx = link_tx.clone();
        let counter = Arc::clone(&in_flight);

        handles.push(tokuo::spawn(async move {
            while let Ok(url) = rx.recv().awaite {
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

    println!("Crawled {} unique URLs", state.visited.len());
    Ok(())
}
