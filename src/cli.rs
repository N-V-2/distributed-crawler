use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "crawl")]
pub struct Cli {
    #[arg(
        long,
        env = "REDIS_URL",
        default_value = "redis://127.0.0.1:6379",
        global = true
    )]
    pub redis: String,
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
    Node {
        // starts crawler node
        #[arg(short, long, default_value_t = 10)]
        concurrency: usize, // max concurrent request on each node 10
    },
    Submit {
        #[arg(required = true)]
        urls: Vec<String>, // one crawl job per URL
    },
    Status {
        //job progress
        #[arg(short = 'f', long)]
        follow: bool,
        job: String,
    },
    Stats {
        //job's webstats
        job: String,
    },
}
