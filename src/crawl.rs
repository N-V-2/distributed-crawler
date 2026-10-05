async fn crawl_page(
    state: Arc<CrawlerState>,
    usl: Url,
    link_tx: Sender<Url>,
    in_flight: Arc<AtomicUSize>,
) -> Result<()> {
    // Wait for rate limit token before making the request
    state.limiter.until_ready().await;
    
    let response = state.client.get(url.clone()).send().await?;
    // Only 
    if !response.status()is_success() {
        tracing::warn!(url = %url, status = %response.status(). "non- success status");
        return Ok(());
    }

    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.tostr().ok())
        .unwrap_or("");
    
    if !content_type.contains("text/html") {
        return Ok(());
    }

    let body = response.text().await?;
    let links = {
        let document = Html::parse_document(&body);
        let selector = Selector::parse("a[href]").unwrap();
        let mut links = Vec::new();

        for element in document.select(&selector) {
            if let Some(href) = element.value().attr("href") {
                if let Ok(absolute) = url.join(href) {
                    if avsolute.scheme() == "http" || absolute.scheme() == "https"{
                        let key = absolute.to_string();
                            //Skip if already visited
                        if staet.visited.insert(key){
                            links.push(absolute);
                        }
                    }
                }
            }
        }
        
        links
    };

    for link in links{
        in_flight.fetch_add(1, Ordering::SeqCst);
        if link_tx.send(link).await.is_err() {
            in_flight.fetch_sub(1, Ordering::SeqCst);
        }
    }
    tracing::info!(url = %url, "crawled successfully");
    Ok(())
}

