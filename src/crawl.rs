use crate::crawler_state::CrawlerState;
use crate::parse::parse_html;
use crate::store::{self, Con};
use crate::url_rules::{canon, ext_of};
use anyhow::Result;
use reqwest::{Client, Response, header::CONTENT_TYPE};
use std::time::Duration;

pub async fn crawl_page(state: &CrawlerState, job: &str, url: &str) -> Result<()> {
    let mut con = state.redis.clone();
    let base = store::base(&mut con, job).await?;
    let Some(response) = get_with_retry(&state.client, url).await else {
        tracing::warn!(%url, " request failed");
        return mark_broken(&mut con, job).await;
    };
    if !response.status().is_success() {
        tracing::warn!(url = %url, status = %response.status(), "non- success status");
        return mark_broken(&mut con, job).await;
    }
    let Some(final_url) = canon(response.url().clone()) else {
        return mark_broken(&mut con, job).await;
    };
    if !final_url.as_str().starts_with(&base) {
        return mark_broken(&mut con, job).await;
    }
    let ext = ext_of(&final_url);
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_html = content_type.contains("text/html") || content_type.contains("application/xhtml");
    let (words, links) = if is_html {
        let Ok(body) = response.text().await else {
            return mark_broken(&mut con, job).await;
        };
        parse_html(&body, &final_url, &base)
    } else {
        drop(response);
        (0, Vec::new())
    };

    let final_str = final_url.to_string();
    if final_str != url && !store::claim(&mut con, job, &final_str).await? {
        store::finish(&mut con, job, "alias", "", 0, &[]).await?;
    } else {
        store::finish(&mut con, job, "file", &ext, words, &links).await?;
    }
    tracing::info!(%url, words, new_links = links.len(),  "crawled successfully");
    Ok(())
}

async fn mark_broken(con: &mut Con, job: &str) -> Result<()> {
    store::finish(con, job, "broken", "", 0, &[]).await?;
    Ok(())
}

async fn get_with_retry(client: &Client, url: &str) -> Option<Response> {
    for attempt in 0..2 {
        match client.get(url).send().await {
            Ok(r) if r.status().is_server_error() && attempt == 0 => {}
            Ok(r) => return Some(r),
            Err(_) if attempt == 0 => {}
            Err(_) => return None,
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    None
}
