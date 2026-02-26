mod cli;
mod github;
mod output;

use anyhow::{Context, Result};
use clap::Parser;

use cli::{Cli, Command};
use github::{api::GitHubClient, checks::normalize_check_runs};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::CheckPr { repo, pr_number } => {
            run_check_pr(&repo, pr_number).await?;
        }
    }

    Ok(())
}

async fn run_check_pr(repo: &str, pr_number: u64) -> Result<()> {
    let (owner, repo_name) = repo
        .split_once('/')
        .with_context(|| format!("invalid repo format '{}': expected owner/repo", repo))?;

    let token =
        std::env::var("GITHUB_TOKEN").context("GITHUB_TOKEN environment variable not set")?;

    let client = GitHubClient::new(token)?;

    let pr = client
        .get_pull_request(owner, repo_name, pr_number)
        .await
        .with_context(|| format!("failed to fetch PR #{}", pr_number))?;

    let check_runs_resp = client
        .get_check_runs(owner, repo_name, &pr.head.sha)
        .await
        .with_context(|| format!("failed to fetch check-runs for sha {}", pr.head.sha))?;

    let checks = normalize_check_runs(&check_runs_resp.check_runs);
    output::print_pr_checks(pr_number, &pr.head.sha, &checks);

    Ok(())
}
