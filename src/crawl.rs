use async_channel::Sender;
use anyhow::Result;
use scraper::{Html, Selector};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use url::Url;
use crate::crawler_state::CrawlerState;

pub fn ext_of(u: &Url) -> String {
    let last = u.path().rsplit('/').next().unwrap_or("");
    match last.rsplit_once('.'){
       Some((_,e)) if !e.is_empty() => e.to_lowercase(),
       _ => "html".to_string(),
    }
}
pub fn normalize(page: &Url, href: &str, base: &str) -> Option<Url> { 
    let mut u = page.join(href).ok()?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return None; // when it is not http or https
    }
    u.set_fragment(None); // drop the pragment
    if !(u.as_str().starts_with(base)){
        return None;
    }
    return Some(u)
}

pub async fn crawl_page(
    state: Arc<CrawlerState>,
    url: Url,
    link_tx: Sender<Url>,
    in_flight: Arc<AtomicUsize>,
) -> Result<()> {
    let response = state.client.get(url.clone()).send().await?;
    // Only 
    if !response.status().is_success() {
        tracing::warn!(url = %url, status = %response.status(), "non- success status");
        return Ok(());
    }
    state.num_files.fetch_add(1, Ordering::SeqCst); //add 1 to aotmic counter
    *state.ext_counts.entry(ext_of(&url)).or_insert(0)+=1; //update extension in Dashmap
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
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
                if let Some(absolute) = normalize(&url, href, &state.base) {
                    //Skip if already visited
                    if state.visited.insert(absolute.to_string()){
                        links.push(absolute);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn e(s: &str) -> String {
        ext_of(&Url::parse(s).unwrap())
    }

    #[test]
    fn extensions() {
        assert_eq!(e("http://h/a/b.JPEG"), "jpeg");
        assert_eq!(e("http://h/api/"), "html");
        assert_eq!(e("http://h/docs/intro"), "html");
        assert_eq!(e("http://h/v1.2/readme"), "html");
        assert_eq!(e("http://h/"), "html");
    }
}
