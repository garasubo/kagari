use chrono::{DateTime, Utc};

use super::model::CheckRun;

#[derive(Debug, Clone)]
pub enum Provider {
    Actions,
    CircleCi,
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CheckStatus {
    Queued,
    InProgress,
    Completed,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conclusion {
    Success,
    Failure,
    Cancelled,
    Skipped,
    Neutral,
    TimedOut,
    ActionRequired,
    Unknown(String),
}

#[derive(Debug, Clone)]
pub struct Check {
    pub provider: Provider,
    pub name: String,
    pub status: CheckStatus,
    pub conclusion: Option<Conclusion>,
    pub details_url: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl Check {
    pub fn is_completed(&self) -> bool {
        matches!(self.status, CheckStatus::Completed)
    }

    pub fn is_failure(&self) -> bool {
        matches!(
            self.conclusion,
            Some(Conclusion::Failure)
                | Some(Conclusion::TimedOut)
                | Some(Conclusion::Cancelled)
                | Some(Conclusion::ActionRequired)
        )
    }
}

fn infer_provider(details_url: Option<&str>) -> Provider {
    match details_url {
        Some(url) if url.contains("github.com") && url.contains("/actions/runs/") => {
            Provider::Actions
        }
        Some(url) if url.contains("circleci.com") => Provider::CircleCi,
        _ => Provider::Other(String::new()),
    }
}

fn parse_status(s: &str) -> CheckStatus {
    match s {
        "queued" => CheckStatus::Queued,
        "in_progress" => CheckStatus::InProgress,
        "completed" => CheckStatus::Completed,
        other => CheckStatus::Unknown(other.to_string()),
    }
}

fn parse_conclusion(s: Option<&str>) -> Option<Conclusion> {
    s.map(|c| match c {
        "success" => Conclusion::Success,
        "failure" => Conclusion::Failure,
        "cancelled" => Conclusion::Cancelled,
        "skipped" => Conclusion::Skipped,
        "neutral" => Conclusion::Neutral,
        "timed_out" => Conclusion::TimedOut,
        "action_required" => Conclusion::ActionRequired,
        other => Conclusion::Unknown(other.to_string()),
    })
}

pub fn normalize_check_runs(runs: &[CheckRun]) -> Vec<Check> {
    runs.iter()
        .map(|run| {
            let provider = infer_provider(run.details_url.as_deref());
            Check {
                provider,
                name: run.name.clone(),
                status: parse_status(&run.status),
                conclusion: parse_conclusion(run.conclusion.as_deref()),
                details_url: run.details_url.clone(),
                started_at: run.started_at,
                completed_at: run.completed_at,
            }
        })
        .collect()
}
