use chrono::{DateTime, Utc};
use serde::Deserialize;

/// Response from GET /repos/{owner}/{repo}/pulls/{pull_number}
#[derive(Debug, Deserialize)]
pub struct PullRequest {
    #[allow(dead_code)]
    pub number: u64,
    pub head: PullRequestHead,
}

#[derive(Debug, Deserialize)]
pub struct PullRequestHead {
    pub sha: String,
}

/// Response from GET /repos/{owner}/{repo}/commits/{ref}/check-runs
#[derive(Debug, Deserialize)]
pub struct CheckRunsResponse {
    #[allow(dead_code)]
    pub total_count: u64,
    pub check_runs: Vec<CheckRun>,
}

#[derive(Debug, Deserialize)]
pub struct CheckRun {
    #[allow(dead_code)]
    pub id: u64,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    pub details_url: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

/// Response from GET /repos/{owner}/{repo}/actions/runs/{run_id}/jobs
#[derive(Debug, Deserialize)]
pub struct JobsResponse {
    pub jobs: Vec<Job>,
}

#[derive(Debug, Deserialize)]
pub struct Job {
    pub id: u64,
    pub name: String,
    pub conclusion: Option<String>,
}

/// Response from GET /repos/{owner}/{repo}/actions/runs?head_sha={sha}
#[derive(Debug, Deserialize)]
pub struct ActionsRunsResponse {
    pub workflow_runs: Vec<WorkflowRun>,
}

#[derive(Debug, Deserialize)]
pub struct WorkflowRun {
    pub id: u64,
    pub name: String,
    #[allow(dead_code)]
    pub head_sha: String,
    #[allow(dead_code)]
    pub html_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{ActionsRunsResponse, CheckRunsResponse};

    #[test]
    fn deserializes_check_runs_fixture() {
        let raw = include_str!("../../tests/fixtures/github_check_runs.json");
        let parsed = serde_json::from_str::<CheckRunsResponse>(raw).expect("fixture should parse");

        assert_eq!(parsed.check_runs.len(), 3);
        assert_eq!(parsed.check_runs[0].name, "build");
    }

    #[test]
    fn deserializes_actions_runs_fixture() {
        let raw = include_str!("../../tests/fixtures/github_actions_runs.json");
        let parsed =
            serde_json::from_str::<ActionsRunsResponse>(raw).expect("fixture should parse");

        assert_eq!(parsed.workflow_runs.len(), 2);
        assert_eq!(parsed.workflow_runs[0].id, 123456789);
    }
}
