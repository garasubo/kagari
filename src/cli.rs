use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "kagari", about = "Monitor GitHub PR CI status")]
pub struct Cli {
    /// Config file path (default: ./.kagari.toml)
    #[arg(long)]
    pub config: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Watch CI status for a GitHub PR
    WatchPr {
        /// [owner/repo] <pr_number>
        #[arg(num_args = 1..=2)]
        args: Vec<String>,
    },
    /// Watch CI status for a specific commit SHA
    WatchSha {
        /// [owner/repo] <sha>
        #[arg(num_args = 1..=2)]
        args: Vec<String>,
    },
}
