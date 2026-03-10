use std::process::ExitCode;

use anyhow::{Context, Result};
use tokio::time::sleep;

use crate::config::WatchSettings;
use crate::github::{
    api::GitHubClient,
    checks::{Check, Provider, extract_actions_run_id, normalize_check_runs},
};
use crate::output;
use crate::state::RerunState;
use std::collections::BTreeSet;

#[derive(Debug, Clone)]
pub enum WatchTarget {
    PullRequest(u64),
    Sha(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RerunTarget {
    pub run_id: u64,
    pub check_name: String,
}

pub async fn run_watch(
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    target: WatchTarget,
    settings: &WatchSettings,
) -> Result<ExitCode> {
    let mut state = RerunState::default();

    loop {
        let (display_name, sha) = match &target {
            WatchTarget::PullRequest(pr_number) => {
                let pr = client
                    .get_pull_request(owner, repo, *pr_number)
                    .await
                    .with_context(|| format!("failed to fetch PR #{}", pr_number))?;
                (format!("PR #{}", pr_number), pr.head.sha)
            }
            WatchTarget::Sha(sha) => (format!("{owner}/{repo}"), sha.clone()),
        };

        if state.reset_if_new_sha(&sha) {
            output::print_sha_change(&display_name, &sha);
        }

        let check_runs_resp = client
            .get_check_runs(owner, repo, &sha)
            .await
            .with_context(|| format!("failed to fetch check-runs for sha {}", sha))?;
        let checks = normalize_check_runs(&check_runs_resp.check_runs);

        output::print_watch_snapshot(&display_name, &sha, &checks, settings.poll);

        if checks.iter().any(|check| check.is_running()) {
            sleep(settings.poll).await;
            continue;
        }

        if checks.is_empty() || checks.iter().all(Check::is_success_like) {
            let success_urls = collect_check_urls(&checks, Check::is_success_like);
            output::print_green(&display_name, &sha);
            output::print_successful_links(&success_urls);
            return Ok(ExitCode::SUCCESS);
        }

        let failure_names = failure_names(&checks);
        let failure_urls = collect_check_urls(&checks, Check::is_failure);
        let rerun_targets = resolve_rerun_targets(client, owner, repo, &sha, &checks).await?;

        if rerun_targets.is_empty() {
            if settings.fetch_logs {
                fetch_and_print_failure_logs(client, owner, repo, &checks).await;
            }
            output::print_give_up(
                &display_name,
                &sha,
                &failure_names,
                &failure_urls,
                "no rerunnable GitHub Actions runs found",
            );
            return Ok(ExitCode::from(2));
        }

        for target in rerun_targets {
            let check = checks
                .iter()
                .find(|check| {
                    check.name == target.check_name && matches!(check.provider, Provider::Actions)
                })
                .with_context(|| {
                    format!(
                        "failed to map rerun target back to check '{}'",
                        target.check_name
                    )
                })?;

            if state.total_reruns() >= settings.max_total_reruns
                || state.reruns_for(check) >= settings.max_reruns_per_check
            {
                if settings.fetch_logs {
                    fetch_and_print_failure_logs(client, owner, repo, &checks).await;
                }
                output::print_give_up(
                    &display_name,
                    &sha,
                    &failure_names,
                    &failure_urls,
                    "rerun limit reached",
                );
                return Ok(ExitCode::from(2));
            }

            if settings.dry_run {
                output::print_rerun_planned(target.run_id, &target.check_name);
            } else {
                client
                    .rerun_failed_jobs(owner, repo, target.run_id)
                    .await
                    .with_context(|| {
                        format!(
                            "failed to rerun failed jobs for workflow run {}",
                            target.run_id
                        )
                    })?;
                output::print_rerun_started(target.run_id, &target.check_name);
            }

            state.record_rerun(check);
        }

        sleep(settings.poll).await;
    }
}

async fn fetch_and_print_failure_logs(
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    checks: &[Check],
) {
    // Collect unique run_ids from failed Actions checks
    let run_ids: BTreeSet<u64> = checks
        .iter()
        .filter(|check| check.is_failure() && matches!(check.provider, Provider::Actions))
        .filter_map(|check| extract_actions_run_id(check.details_url.as_deref()))
        .collect();

    for run_id in run_ids {
        let jobs = match client.get_run_jobs(owner, repo, run_id).await {
            Ok(resp) => resp.jobs,
            Err(err) => {
                eprintln!("warning: failed to fetch jobs for run {run_id}: {err:#}");
                continue;
            }
        };

        let failed_jobs = jobs.iter().filter(|job| {
            matches!(
                job.conclusion.as_deref(),
                Some("failure") | Some("cancelled")
            )
        });

        for job in failed_jobs {
            let log = match client.get_job_logs(owner, repo, job.id).await {
                Ok(log) => log,
                Err(err) => {
                    eprintln!(
                        "warning: failed to fetch logs for job '{}': {err:#}",
                        job.name
                    );
                    continue;
                }
            };
            output::print_job_log(&job.name, &log);
        }
    }
}

async fn resolve_rerun_targets(
    client: &GitHubClient,
    owner: &str,
    repo: &str,
    sha: &str,
    checks: &[Check],
) -> Result<Vec<RerunTarget>> {
    let mut rerun_targets = Vec::new();
    let mut unresolved = Vec::new();

    for check in checks.iter().filter(|check| check.is_failure()) {
        if !matches!(check.provider, Provider::Actions) {
            continue;
        }

        if let Some(run_id) = extract_actions_run_id(check.details_url.as_deref()) {
            rerun_targets.push(RerunTarget {
                run_id,
                check_name: check.name.clone(),
            });
        } else {
            unresolved.push(check.name.clone());
        }
    }

    if unresolved.is_empty() {
        return Ok(dedupe_rerun_targets(rerun_targets));
    }

    let actions_runs = client
        .get_actions_runs_by_head_sha(owner, repo, sha)
        .await
        .with_context(|| format!("failed to resolve workflow runs for sha {}", sha))?;

    for check_name in unresolved {
        if let Some(run) = actions_runs
            .workflow_runs
            .iter()
            .find(|run| run.name == check_name)
        {
            rerun_targets.push(RerunTarget {
                run_id: run.id,
                check_name,
            });
        }
    }

    Ok(dedupe_rerun_targets(rerun_targets))
}

fn dedupe_rerun_targets(mut rerun_targets: Vec<RerunTarget>) -> Vec<RerunTarget> {
    rerun_targets.sort_by_key(|target| (target.run_id, target.check_name.clone()));
    rerun_targets.dedup_by(|left, right| left.run_id == right.run_id);
    rerun_targets
}

fn failure_names(checks: &[Check]) -> Vec<String> {
    checks
        .iter()
        .filter(|check| check.is_failure())
        .map(|check| check.name.clone())
        .collect()
}

fn collect_check_urls<F>(checks: &[Check], predicate: F) -> Vec<String>
where
    F: Fn(&Check) -> bool,
{
    checks
        .iter()
        .filter(|check| predicate(check))
        .filter_map(|check| check.details_url.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::github::checks::{CheckStatus, Conclusion};

    use super::{RerunTarget, collect_check_urls, dedupe_rerun_targets, failure_names};
    use crate::github::checks::{Check, Provider};

    fn sample_check(name: &str, conclusion: Conclusion) -> Check {
        Check {
            provider: Provider::Actions,
            name: name.to_string(),
            status: CheckStatus::Completed,
            conclusion: Some(conclusion),
            details_url: None,
            started_at: None,
            completed_at: None,
        }
    }

    fn sample_check_with_url(
        name: &str,
        conclusion: Conclusion,
        details_url: Option<&str>,
    ) -> Check {
        Check {
            details_url: details_url.map(ToString::to_string),
            ..sample_check(name, conclusion)
        }
    }

    #[test]
    fn dedupes_duplicate_run_ids() {
        let deduped = dedupe_rerun_targets(vec![
            RerunTarget {
                run_id: 10,
                check_name: "test".to_string(),
            },
            RerunTarget {
                run_id: 10,
                check_name: "test (ubuntu)".to_string(),
            },
        ]);

        assert_eq!(deduped.len(), 1);
    }

    #[test]
    fn returns_only_failure_names() {
        let failures = failure_names(&[
            sample_check("test", Conclusion::Failure),
            sample_check("build", Conclusion::Success),
            sample_check("lint", Conclusion::Cancelled),
        ]);

        assert_eq!(failures, vec!["test".to_string(), "lint".to_string()]);
    }

    #[test]
    fn collects_only_success_like_urls() {
        let urls = collect_check_urls(
            &[
                sample_check_with_url(
                    "build",
                    Conclusion::Success,
                    Some("https://example.com/build"),
                ),
                sample_check_with_url(
                    "lint",
                    Conclusion::Skipped,
                    Some("https://example.com/lint"),
                ),
                sample_check_with_url(
                    "test",
                    Conclusion::Failure,
                    Some("https://example.com/test"),
                ),
                sample_check_with_url("docs", Conclusion::Neutral, None),
            ],
            Check::is_success_like,
        );

        assert_eq!(
            urls,
            vec![
                "https://example.com/build".to_string(),
                "https://example.com/lint".to_string(),
            ]
        );
    }

    #[test]
    fn collects_only_failure_urls() {
        let urls = collect_check_urls(
            &[
                sample_check_with_url(
                    "build",
                    Conclusion::Success,
                    Some("https://example.com/build"),
                ),
                sample_check_with_url(
                    "test",
                    Conclusion::Failure,
                    Some("https://example.com/test"),
                ),
                sample_check_with_url("lint", Conclusion::Cancelled, None),
                sample_check_with_url(
                    "deploy",
                    Conclusion::TimedOut,
                    Some("https://example.com/deploy"),
                ),
            ],
            Check::is_failure,
        );

        assert_eq!(
            urls,
            vec![
                "https://example.com/test".to_string(),
                "https://example.com/deploy".to_string(),
            ]
        );
    }
}
