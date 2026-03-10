use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "kagari", about = "Monitor GitHub PR CI status")]
pub struct Cli {
    /// Config file path (default: ./.kagari.toml)
    #[arg(long)]
    pub config: Option<String>,

    /// Maximum reruns allowed per failed check name within a single SHA
    #[arg(long)]
    pub max_reruns_per_check: Option<usize>,

    /// Maximum total reruns allowed within a single SHA
    #[arg(long)]
    pub max_total_reruns: Option<usize>,

    /// Poll interval in seconds while waiting for checks to settle
    #[arg(long)]
    pub poll: Option<u64>,

    /// Print rerun actions without calling the rerun API
    #[arg(long)]
    pub dry_run: bool,

    /// Do not fetch and print failure logs when giving up
    #[arg(long)]
    pub no_fetch_logs: bool,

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
