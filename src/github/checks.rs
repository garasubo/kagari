use chrono::{DateTime, Utc};

use super::model::CheckRun;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Provider {
    Actions,
    CircleCi,
    Other,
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
    #[allow(dead_code)]
    pub started_at: Option<DateTime<Utc>>,
    #[allow(dead_code)]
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

    pub fn is_running(&self) -> bool {
        matches!(self.status, CheckStatus::Queued | CheckStatus::InProgress)
    }

    pub fn is_success_like(&self) -> bool {
        matches!(
            self.conclusion,
            Some(Conclusion::Success) | Some(Conclusion::Skipped) | Some(Conclusion::Neutral)
        )
    }
}

fn infer_provider(details_url: Option<&str>) -> Provider {
    match details_url {
        Some(url) if url.contains("github.com") && url.contains("/actions/runs/") => {
            Provider::Actions
        }
        Some(url) if url.contains("circleci.com") => Provider::CircleCi,
        _ => Provider::Other,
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

pub fn extract_actions_run_id(details_url: Option<&str>) -> Option<u64> {
    let url = details_url?;
    let marker = "/actions/runs/";
    let start = url.find(marker)? + marker.len();
    let digits = url[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>();

    if digits.is_empty() {
        return None;
    }

    digits.parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::extract_actions_run_id;

    #[test]
    fn extracts_actions_run_id_from_url() {
        let run_id = extract_actions_run_id(Some(
            "https://github.com/org/repo/actions/runs/123456789/job/987654321",
        ));

        assert_eq!(run_id, Some(123456789));
    }

    #[test]
    fn returns_none_when_url_has_no_run_id() {
        let run_id = extract_actions_run_id(Some("https://github.com/org/repo/actions"));

        assert_eq!(run_id, None);
    }
}
