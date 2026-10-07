mod cli;
mod commands;
mod crawl;
mod crawler_state;
mod node;
mod parse;
mod store;
mod url_rules;
use anyhow::Result;
use clap::Parser;
use cli::{Cli, Cmd};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Node { concurrency } => commands::start_node(&cli.redis, concurrency).await,
        Cmd::Submit { urls } => commands::submit(&cli.redis, urls).await,
        Cmd::Status { follow, job } => commands::status(&cli.redis, &job, follow).await,
        Cmd::Stats { job } => commands::stats(&cli.redis, &job).await,
    }
}
