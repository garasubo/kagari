use serde::Deserialize;

/// GET /project/{project-slug}/pipeline
#[derive(Debug, Deserialize)]
pub struct PipelinesResponse {
    pub items: Vec<Pipeline>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Pipeline {
    pub id: String,
    pub number: u64,
    pub vcs: Option<PipelineVcs>,
}

#[derive(Debug, Deserialize)]
pub struct PipelineVcs {
    pub revision: String,
    pub branch: Option<String>,
}

/// GET /pipeline/{pipeline-id}/workflow
#[derive(Debug, Deserialize)]
pub struct WorkflowsResponse {
    pub items: Vec<Workflow>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub status: String,
    pub pipeline_id: String,
    pub pipeline_number: u64,
}

/// GET /workflow/{workflow-id}/job
#[derive(Debug, Deserialize)]
pub struct WorkflowJobsResponse {
    pub items: Vec<WorkflowJob>,
    pub next_page_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WorkflowJob {
    pub id: Option<String>,
    pub name: String,
    pub job_number: Option<u64>,
    pub status: String,
    #[serde(rename = "type")]
    pub job_type: String,
}

/// GET /api/v1.1/project/github/{org}/{repo}/{build_num}
#[derive(Debug, Deserialize)]
pub struct JobDetails {
    pub steps: Vec<JobStep>,
}

#[derive(Debug, Deserialize)]
pub struct JobStep {
    pub name: String,
    pub actions: Vec<JobAction>,
}

#[derive(Debug, Deserialize)]
pub struct JobAction {
    pub name: Option<String>,
    pub bash_command: Option<String>,
    pub output_url: Option<String>,
    pub failed: Option<bool>,
}

/// Response from each step's output_url (pre-signed S3 URL)
#[derive(Debug, Deserialize)]
pub struct JobOutputEntry {
    pub message: String,
    pub truncated: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_pipelines_fixture() {
        let json = include_str!("../../tests/fixtures/circleci_pipelines.json");
        let resp: PipelinesResponse = serde_json::from_str(json).expect("failed to deserialize");
        assert_eq!(resp.items.len(), 2);
        assert_eq!(resp.items[0].id, "pipeline-uuid-1");
        assert_eq!(resp.items[0].number, 42);
        let vcs = resp.items[0].vcs.as_ref().unwrap();
        assert_eq!(vcs.revision, "0123456789abcdef0123456789abcdef01234567");
        assert_eq!(vcs.branch.as_deref(), Some("main"));
        assert!(resp.next_page_token.is_none());
    }

    #[test]
    fn deserializes_workflows_fixture() {
        let json = include_str!("../../tests/fixtures/circleci_workflows.json");
        let resp: WorkflowsResponse = serde_json::from_str(json).expect("failed to deserialize");
        assert_eq!(resp.items.len(), 2);
        assert_eq!(resp.items[0].id, "workflow-uuid-1");
        assert_eq!(resp.items[0].status, "failed");
        assert_eq!(resp.items[1].status, "success");
    }

    #[test]
    fn deserializes_workflow_jobs_fixture() {
        let json = include_str!("../../tests/fixtures/circleci_workflow_jobs.json");
        let resp: WorkflowJobsResponse =
            serde_json::from_str(json).expect("failed to deserialize");
        assert_eq!(resp.items.len(), 3);
        // Normal build job
        assert_eq!(resp.items[0].name, "test");
        assert_eq!(resp.items[0].job_number, Some(100));
        assert_eq!(resp.items[0].job_type, "build");
        // Approval job with null fields
        assert_eq!(resp.items[2].name, "approve-deploy");
        assert!(resp.items[2].id.is_none());
        assert!(resp.items[2].job_number.is_none());
        assert_eq!(resp.items[2].job_type, "approval");
    }

    #[test]
    fn deserializes_job_details_fixture() {
        let json = include_str!("../../tests/fixtures/circleci_job_details.json");
        let details: JobDetails = serde_json::from_str(json).expect("failed to deserialize");
        assert_eq!(details.steps.len(), 3);
        assert_eq!(details.steps[0].name, "Checkout code");
        assert!(details.steps[0].actions[0].output_url.is_some());
        assert_eq!(details.steps[1].name, "Run tests");
    }

    #[test]
    fn deserializes_job_output_fixture() {
        let json = include_str!("../../tests/fixtures/circleci_job_output.json");
        let entries: Vec<JobOutputEntry> =
            serde_json::from_str(json).expect("failed to deserialize");
        assert_eq!(entries.len(), 2);
        assert!(entries[0].message.contains("Test output line 1"));
        assert!(!entries[0].truncated);
    }
}
