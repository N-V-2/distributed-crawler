use reqwest::Client;
use dashmap::{DashSet,DashMap};
use std::sync::atomic::{AtomicU64, AtomicUsize};
//Shared state across crawler tasks
pub struct CrawlerState{
    pub client: Client,
    pub visited: DashSet<String>, //track URLs that already fetched 
    pub base:String,
    // the total number of (unique) files found
    pub num_files: AtomicUsize,
    // the total number of (unique) file extensions (.jpg is different from .jpeg)
    pub num_exts: AtomicU64,
    // the total number of files for each extension
    pub ext_counts: DashMap<String, usize>,
    pub total_word_count: AtomicU64,
}

impl CrawlerState { 
    pub fn new(base: String) -> Self{
        let client = Client::builder()
            .user_agent("MyCrawler/1.0")
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("failed to build HTTP client");
        Self{
            client,
            visited: DashSet::new(),
            base,
            num_files: AtomicUsize::new(0),
            num_exts: AtomicU64::new(0),
            ext_counts: DashMap::new(),
            total_word_count: AtomicU64::new(0),
        }
    }
}

