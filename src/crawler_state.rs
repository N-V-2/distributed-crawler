use anyhow::Result;
use redis::aio::MultiplexedConnection;
use reqwest::{Client, redirect::Policy};
use std::time::Duration;

use crate::store;

pub struct CrawlerState {
    pub client: Client,
    pub redis: MultiplexedConnection,
}

impl CrawlerState {
    pub async fn new(redis_url: &str) -> Result<Self> {
        let client = Client::builder()
            .user_agent("MyCrawler/1.0")
            .timeout(Duration::from_secs(10))
            .redirect(Policy::limited(10))
            .build()?;
        let redis = store::connect(redis_url).await?;
        Ok(Self { client, redis })
    }
}
