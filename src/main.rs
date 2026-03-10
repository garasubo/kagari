mod circleci;
mod cli;
mod config;
mod engine;
mod github;
mod output;
mod state;

use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::Parser;

use cli::{Cli, Command};
use config::{resolve_repository, resolve_watch_settings};
use circleci::api::CircleCiClient;
use engine::{WatchTarget, run_watch};
use github::api::GitHubClient;

#[tokio::main]
async fn main() -> ExitCode {
    match real_main().await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{err:#}");
            ExitCode::FAILURE
        }
    }
}

async fn real_main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let watch_settings = resolve_watch_settings(
        cli.max_reruns_per_check,
        cli.max_total_reruns,
        cli.poll,
        cli.dry_run,
        cli.no_fetch_logs,
        cli.config.as_deref(),
    )?;

    let token =
        std::env::var("GITHUB_TOKEN").context("GITHUB_TOKEN environment variable not set")?;
    let client = GitHubClient::new(token)?;

    let circleci_client = std::env::var("CIRCLECI_TOKEN")
        .ok()
        .map(CircleCiClient::new)
        .transpose()?;

    match cli.command {
        Command::WatchPr { args } => {
            let (repo, pr_number) = parse_watch_pr_args(&args)?;
            let repo = resolve_repository(repo, cli.config.as_deref())?;
            let (owner, repo_name) = split_repo(&repo)?;
            run_watch(
                &client,
                circleci_client.as_ref(),
                owner,
                repo_name,
                WatchTarget::PullRequest(pr_number),
                &watch_settings,
            )
            .await
        }
        Command::WatchSha { args } => {
            let (repo, sha) = parse_watch_sha_args(&args)?;
            let repo = resolve_repository(repo, cli.config.as_deref())?;
            let (owner, repo_name) = split_repo(&repo)?;
            run_watch(
                &client,
                circleci_client.as_ref(),
                owner,
                repo_name,
                WatchTarget::Sha(sha.to_string()),
                &watch_settings,
            )
            .await
        }
    }
}

fn split_repo(repo: &str) -> Result<(&str, &str)> {
    repo.split_once('/')
        .with_context(|| format!("invalid repo format '{}': expected owner/repo", repo))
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
