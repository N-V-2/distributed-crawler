use reqwest::Client;
use dashmap::DashSet;
use async_channel::Sender;
use anyhow::Result;
use governor::{Quota, RrateLimiter};
use scrapwer::{Html, Selector};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use url::Url;

//Shared state across craler tasks
struct CrawlerState{
    client: Client,
    visited: DashSet<String>, //track URLs that already fetched 
    limiter: RateLimiter<
        governor::state::NotKeyed,
        governor::state::InMemoryState,
        governor::clock::DefaultClock,
    >,
}

Imp CrawlerState { 
    fn new(requests_per_second: u32) -> Self{
        let client = Client::builder()
            .user_agent("MyCrawler/1.0")
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("failed to build HTTP client");
        // Allow 'requests_per_second' cells per second
        let quota = Quota::per_second(NonZeroU32::new(requests_per_second).unwrap());
        let limiter = RateLimiter::direct(quota); //ensure it stay under a configurable
                                                  //requests-per second ceiling
        Self{
            client,
            visited: DashSet::new(),
            limiter,
        }
    }
}

