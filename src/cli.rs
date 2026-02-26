use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "kagari", about = "Monitor GitHub PR CI status")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Fetch and display CI status for a GitHub PR
    CheckPr {
        /// Repository in owner/repo format
        repo: String,
        /// PR number
        pr_number: u64,
    },
}
