mod cli;
mod config;
mod github;
mod output;

use anyhow::{Context, Result};
use clap::Parser;
use tokio::time::{Duration, sleep};

use cli::{Cli, Command};
use config::resolve_repository;
use github::{
    api::GitHubClient,
    checks::{Check, CheckStatus, normalize_check_runs},
};

const WATCH_PR_POLL_INTERVAL_SECS: u64 = 10;

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::WatchPr { args } => {
            let (repo, pr_number) = parse_watch_pr_args(&args)?;
            run_watch_pr(cli.config.as_deref(), repo, pr_number).await?;
        }
        Command::WatchSha { args } => {
            let (repo, sha) = parse_watch_sha_args(&args)?;
            run_watch_sha(cli.config.as_deref(), repo, sha).await?;
        }
    }

    Ok(())
}

async fn run_watch_pr(
    config_path: Option<&str>,
    cli_repo: Option<&str>,
    pr_number: u64,
) -> Result<()> {
    let repo = resolve_repository(cli_repo, config_path)?;
    let (owner, repo_name) = repo
        .split_once('/')
        .with_context(|| format!("invalid repo format '{}': expected owner/repo", repo))?;

    let token =
        std::env::var("GITHUB_TOKEN").context("GITHUB_TOKEN environment variable not set")?;

    let client = GitHubClient::new(token)?;

    loop {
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

        if !has_running_checks(&checks) {
            break;
        }

        println!(
            "Some CI jobs are still running. Waiting {}s before next check...\n",
            WATCH_PR_POLL_INTERVAL_SECS
        );
        sleep(Duration::from_secs(WATCH_PR_POLL_INTERVAL_SECS)).await;
    }

    Ok(())
}

async fn run_watch_sha(config_path: Option<&str>, cli_repo: Option<&str>, sha: &str) -> Result<()> {
    let repo = resolve_repository(cli_repo, config_path)?;
    let (owner, repo_name) = repo
        .split_once('/')
        .with_context(|| format!("invalid repo format '{}': expected owner/repo", repo))?;

    let token =
        std::env::var("GITHUB_TOKEN").context("GITHUB_TOKEN environment variable not set")?;

    let client = GitHubClient::new(token)?;
    let check_runs_resp = client
        .get_check_runs(owner, repo_name, sha)
        .await
        .with_context(|| format!("failed to fetch check-runs for sha {}", sha))?;

    let checks = normalize_check_runs(&check_runs_resp.check_runs);
    output::print_sha_checks(&repo, sha, &checks);
    Ok(())
}

fn parse_watch_pr_args(args: &[String]) -> Result<(Option<&str>, u64)> {
    match args {
        [pr_number] => {
            let pr_number = pr_number
                .parse::<u64>()
                .with_context(|| format!("invalid PR number '{}'", pr_number))?;
            Ok((None, pr_number))
        }
        [repo, pr_number] => {
            let pr_number = pr_number
                .parse::<u64>()
                .with_context(|| format!("invalid PR number '{}'", pr_number))?;
            Ok((Some(repo.as_str()), pr_number))
        }
        _ => unreachable!("clap enforces 1..=2 args"),
    }
}

fn parse_watch_sha_args(args: &[String]) -> Result<(Option<&str>, &str)> {
    match args {
        [sha] => Ok((None, sha.as_str())),
        [repo, sha] => Ok((Some(repo.as_str()), sha.as_str())),
        _ => unreachable!("clap enforces 1..=2 args"),
    }
}

fn has_running_checks(checks: &[Check]) -> bool {
    checks
        .iter()
        .any(|check| matches!(check.status, CheckStatus::Queued | CheckStatus::InProgress))
}
