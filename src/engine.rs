use std::process::ExitCode;

use anyhow::{Context, Result};
use tokio::time::sleep;

use crate::circleci::api::CircleCiClient;
use crate::circleci::resolve::{
    build_project_slug, extract_workflow_id_from_url, resolve_workflow_ids_by_sha,
};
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
pub enum RerunTarget {
    Actions {
        run_id: u64,
        check_name: String,
    },
    CircleCi {
        workflow_id: String,
        check_name: String,
    },
}

impl RerunTarget {
    fn check_name(&self) -> &str {
        match self {
            Self::Actions { check_name, .. } => check_name,
            Self::CircleCi { check_name, .. } => check_name,
        }
    }

    fn provider(&self) -> Provider {
        match self {
            Self::Actions { .. } => Provider::Actions,
            Self::CircleCi { .. } => Provider::CircleCi,
        }
    }
}

pub async fn run_watch(
    github_client: &GitHubClient,
    circleci_client: Option<&CircleCiClient>,
    owner: &str,
    repo: &str,
    target: WatchTarget,
    settings: &WatchSettings,
) -> Result<ExitCode> {
    let mut state = RerunState::default();

    loop {
        let (display_name, sha) = match &target {
            WatchTarget::PullRequest(pr_number) => {
                let pr = github_client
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

        let check_runs_resp = github_client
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
        let rerun_targets =
            resolve_rerun_targets(github_client, circleci_client, owner, repo, &sha, &checks)
                .await?;

        if rerun_targets.is_empty() {
            if settings.fetch_logs {
                fetch_and_print_failure_logs(github_client, circleci_client, owner, repo, &checks)
                    .await;
            }
            output::print_give_up(
                &display_name,
                &sha,
                &failure_names,
                &failure_urls,
                "no rerunnable CI runs found",
            );
            return Ok(ExitCode::from(2));
        }

        for target in rerun_targets {
            let provider = target.provider();
            let check = checks
                .iter()
                .find(|check| check.name == target.check_name() && check.provider == provider)
                .with_context(|| {
                    format!(
                        "failed to map rerun target back to check '{}'",
                        target.check_name()
                    )
                })?;

            if state.total_reruns() >= settings.max_total_reruns
                || state.reruns_for(check) >= settings.max_reruns_per_check
            {
                if settings.fetch_logs {
                    fetch_and_print_failure_logs(
                        github_client,
                        circleci_client,
                        owner,
                        repo,
                        &checks,
                    )
                    .await;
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

            match &target {
                RerunTarget::Actions { run_id, check_name } => {
                    if settings.dry_run {
                        output::print_rerun_planned_actions(*run_id, check_name);
                    } else {
                        github_client
                            .rerun_failed_jobs(owner, repo, *run_id)
                            .await
                            .with_context(|| {
                                format!(
                                    "failed to rerun failed jobs for workflow run {}",
                                    run_id
                                )
                            })?;
                        output::print_rerun_started_actions(*run_id, check_name);
                    }
                }
                RerunTarget::CircleCi {
                    workflow_id,
                    check_name,
                } => {
                    // circleci_client is guaranteed Some here: we only produce CircleCi
                    // targets when the client is available in resolve_rerun_targets.
                    let cci = circleci_client.expect("CircleCi target requires circleci_client");
                    if settings.dry_run {
                        output::print_rerun_planned_circleci(workflow_id, check_name);
                    } else {
                        cci.rerun_workflow_from_failed(workflow_id)
                            .await
                            .with_context(|| {
                                format!(
                                    "failed to rerun CircleCI workflow {}",
                                    workflow_id
                                )
                            })?;
                        output::print_rerun_started_circleci(workflow_id, check_name);
                    }
                }
            }

            state.record_rerun(check);
        }

        sleep(settings.poll).await;
    }
}

async fn fetch_and_print_failure_logs(
    github_client: &GitHubClient,
    circleci_client: Option<&CircleCiClient>,
    owner: &str,
    repo: &str,
    checks: &[Check],
) {
    // GitHub Actions logs
    let run_ids: BTreeSet<u64> = checks
        .iter()
        .filter(|check| check.is_failure() && matches!(check.provider, Provider::Actions))
        .filter_map(|check| extract_actions_run_id(check.details_url.as_deref()))
        .collect();

    for run_id in run_ids {
        let jobs = match github_client.get_run_jobs(owner, repo, run_id).await {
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
            let log = match github_client.get_job_logs(owner, repo, job.id).await {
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

    // CircleCI logs: collect unique workflow IDs, then enumerate failed jobs
    if let Some(cci) = circleci_client {
        let workflow_ids: BTreeSet<String> = checks
            .iter()
            .filter(|c| c.is_failure() && matches!(c.provider, Provider::CircleCi))
            .filter_map(|c| {
                extract_workflow_id_from_url(c.details_url.as_deref().unwrap_or(""))
            })
            .collect();

        println!("found {} workflow ids", workflow_ids.len());

        for workflow_id in &workflow_ids {
            let jobs = match cci.get_jobs_for_workflow(workflow_id).await {
                Ok(resp) => resp.items,
                Err(err) => {
                    eprintln!(
                        "warning: failed to fetch jobs for workflow {workflow_id}: {err:#}"
                    );
                    continue;
                }
            };
            println!("found {} jobs", jobs.len());

            for job in jobs
                .iter()
                .filter(|j| matches!(j.status.as_str(), "failed" | "canceled") && j.job_number.is_some())
            {
                let job_number = job.job_number.unwrap();
                println!("job {job_number}: {}", job.status);
                let steps = match cci.get_job_output(owner, repo, job_number).await {
                    Ok(steps) => steps,
                    Err(err) => {
                        eprintln!(
                            "warning: failed to fetch CircleCI logs for job '{}' #{job_number}: {err:#}",
                            job.name
                        );
                        continue;
                    }
                };
                for (label, log) in &steps {
                    output::print_circleci_step_log(&job.name, label, log);
                }
            }
        }
    }
}

async fn resolve_rerun_targets(
    github_client: &GitHubClient,
    circleci_client: Option<&CircleCiClient>,
    owner: &str,
    repo: &str,
    sha: &str,
    checks: &[Check],
) -> Result<Vec<RerunTarget>> {
    let mut rerun_targets = Vec::new();
    let mut actions_unresolved = Vec::new();
    let mut circleci_unresolved = Vec::new();

    for check in checks.iter().filter(|check| check.is_failure()) {
        match check.provider {
            Provider::Actions => {
                if let Some(run_id) = extract_actions_run_id(check.details_url.as_deref()) {
                    rerun_targets.push(RerunTarget::Actions {
                        run_id,
                        check_name: check.name.clone(),
                    });
                } else {
                    actions_unresolved.push(check.name.clone());
                }
            }
            Provider::CircleCi => {
                if let Some(cci) = circleci_client {
                    if let Some(workflow_id) =
                        extract_workflow_id_from_url(check.details_url.as_deref().unwrap_or(""))
                    {
                        rerun_targets.push(RerunTarget::CircleCi {
                            workflow_id,
                            check_name: check.name.clone(),
                        });
                    } else {
                        circleci_unresolved.push((check.name.clone(), cci));
                    }
                } else {
                    eprintln!(
                        "warning: CircleCI check '{}' failed but CIRCLECI_TOKEN is not set; skipping rerun",
                        check.name
                    );
                }
            }
            Provider::Other => {}
        }
    }

    // GitHub Actions fallback: resolve by SHA
    if !actions_unresolved.is_empty() {
        let actions_runs = github_client
            .get_actions_runs_by_head_sha(owner, repo, sha)
            .await
            .with_context(|| format!("failed to resolve workflow runs for sha {}", sha))?;

        for check_name in actions_unresolved {
            if let Some(run) = actions_runs
                .workflow_runs
                .iter()
                .find(|run| run.name == check_name)
            {
                rerun_targets.push(RerunTarget::Actions {
                    run_id: run.id,
                    check_name,
                });
            }
        }
    }

    // CircleCI fallback: resolve by SHA via pipeline API
    // Collect unique (client, check_name) pairs that need fallback
    for (check_name, cci) in circleci_unresolved {
        let project_slug = build_project_slug(owner, repo);
        let workflow_ids =
            resolve_workflow_ids_by_sha(cci, &project_slug, sha, None).await?;
        for workflow_id in workflow_ids {
            rerun_targets.push(RerunTarget::CircleCi {
                workflow_id,
                check_name: check_name.clone(),
            });
        }
    }

    Ok(dedupe_rerun_targets(rerun_targets))
}

fn dedupe_rerun_targets(mut rerun_targets: Vec<RerunTarget>) -> Vec<RerunTarget> {
    // Sort: Actions first (by run_id), then CircleCI (by workflow_id)
    rerun_targets.sort_by(|a, b| match (a, b) {
        (
            RerunTarget::Actions {
                run_id: r1,
                check_name: n1,
            },
            RerunTarget::Actions {
                run_id: r2,
                check_name: n2,
            },
        ) => r1.cmp(r2).then(n1.cmp(n2)),
        (
            RerunTarget::CircleCi {
                workflow_id: w1,
                check_name: n1,
            },
            RerunTarget::CircleCi {
                workflow_id: w2,
                check_name: n2,
            },
        ) => w1.cmp(w2).then(n1.cmp(n2)),
        (RerunTarget::Actions { .. }, RerunTarget::CircleCi { .. }) => std::cmp::Ordering::Less,
        (RerunTarget::CircleCi { .. }, RerunTarget::Actions { .. }) => std::cmp::Ordering::Greater,
    });

    rerun_targets.dedup_by(|left, right| match (left, right) {
        (
            RerunTarget::Actions { run_id: r1, .. },
            RerunTarget::Actions { run_id: r2, .. },
        ) => r1 == r2,
        (
            RerunTarget::CircleCi {
                workflow_id: w1, ..
            },
            RerunTarget::CircleCi {
                workflow_id: w2, ..
            },
        ) => w1 == w2,
        _ => false,
    });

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
            RerunTarget::Actions {
                run_id: 10,
                check_name: "test".to_string(),
            },
            RerunTarget::Actions {
                run_id: 10,
                check_name: "test (ubuntu)".to_string(),
            },
        ]);

        assert_eq!(deduped.len(), 1);
    }

    #[test]
    fn dedupes_duplicate_workflow_ids() {
        let deduped = dedupe_rerun_targets(vec![
            RerunTarget::CircleCi {
                workflow_id: "wf-uuid-1".to_string(),
                check_name: "build".to_string(),
            },
            RerunTarget::CircleCi {
                workflow_id: "wf-uuid-1".to_string(),
                check_name: "test".to_string(),
            },
        ]);

        assert_eq!(deduped.len(), 1);
    }

    #[test]
    fn does_not_dedup_across_providers() {
        let deduped = dedupe_rerun_targets(vec![
            RerunTarget::Actions {
                run_id: 10,
                check_name: "build".to_string(),
            },
            RerunTarget::CircleCi {
                workflow_id: "wf-uuid-1".to_string(),
                check_name: "test".to_string(),
            },
        ]);

        assert_eq!(deduped.len(), 2);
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
