use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{Client, Method, Response};
use serde::Serialize;
use tokio::time::sleep;

use super::model::{JobDetails, JobOutputEntry, PipelinesResponse, WorkflowJobsResponse, WorkflowsResponse};

fn is_transient_error(err: &reqwest::Error) -> bool {
    err.is_request() || err.is_connect() || err.is_timeout()
}

pub struct CircleCiClient {
    client: Client,
    token: String,
    base_url: String,
    base_url_v1: String,
}

impl CircleCiClient {
    pub fn new(token: String) -> Result<Self> {
        let client = Client::builder()
            .user_agent("kagari/0.1.0")
            .build()
            .context("failed to build HTTP client")?;
        Ok(Self {
            client,
            token,
            base_url: "https://circleci.com/api/v2".to_string(),
            base_url_v1: "https://circleci.com/api/v1.1".to_string(),
        })
    }

    fn base_request(&self, method: Method, url: &str) -> reqwest::RequestBuilder {
        self.client
            .request(method, url)
            .header("Circle-Token", &self.token)
            .header("Accept", "application/json")
    }

    async fn send_with_retry(&self, method: Method, url: &str) -> Result<Response> {
        const MAX_ATTEMPTS: u32 = 3;
        let mut delay = Duration::from_secs(1);

        for attempt in 0..MAX_ATTEMPTS {
            match self.base_request(method.clone(), url).send().await {
                Ok(resp) => return Ok(resp),
                Err(err) if is_transient_error(&err) && attempt + 1 < MAX_ATTEMPTS => {
                    eprintln!(
                        "warning: transient network error (attempt {}/{}), retrying in {}s: {err}",
                        attempt + 1,
                        MAX_ATTEMPTS,
                        delay.as_secs(),
                    );
                    sleep(delay).await;
                    delay *= 2;
                }
                Err(err) => return Err(err.into()),
            }
        }
        unreachable!()
    }

    async fn post_json_with_retry<B: Serialize>(&self, url: &str, body: &B) -> Result<Response> {
        const MAX_ATTEMPTS: u32 = 3;
        let mut delay = Duration::from_secs(1);

        for attempt in 0..MAX_ATTEMPTS {
            match self
                .base_request(Method::POST, url)
                .json(body)
                .send()
                .await
            {
                Ok(resp) => return Ok(resp),
                Err(err) if is_transient_error(&err) && attempt + 1 < MAX_ATTEMPTS => {
                    eprintln!(
                        "warning: transient network error (attempt {}/{}), retrying in {}s: {err}",
                        attempt + 1,
                        MAX_ATTEMPTS,
                        delay.as_secs(),
                    );
                    sleep(delay).await;
                    delay *= 2;
                }
                Err(err) => return Err(err.into()),
            }
        }
        unreachable!()
    }

    async fn check_status(resp: Response) -> Result<Response> {
        let status = resp.status();
        if status.is_client_error() || status.is_server_error() {
            let url = resp.url().to_string();
            let body = resp.text().await.unwrap_or_default();
            bail!("CircleCI API error {status} for {url}\n  {body}");
        }
        Ok(resp)
    }

    /// GET /project/{project-slug}/pipeline[?branch={branch}]
    pub async fn get_pipelines_for_project(
        &self,
        project_slug: &str,
        branch: Option<&str>,
    ) -> Result<PipelinesResponse> {
        let mut url = format!("{}/project/{}/pipeline", self.base_url, project_slug);
        if let Some(branch) = branch {
            url.push_str(&format!("?branch={}", branch));
        }
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET CircleCI pipelines failed")?;
        Self::check_status(resp)
            .await?
            .json::<PipelinesResponse>()
            .await
            .context("failed to deserialize PipelinesResponse")
    }

    /// GET /pipeline/{pipeline-id}/workflow
    pub async fn get_workflows_for_pipeline(
        &self,
        pipeline_id: &str,
    ) -> Result<WorkflowsResponse> {
        let url = format!("{}/pipeline/{}/workflow", self.base_url, pipeline_id);
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET CircleCI workflows failed")?;
        Self::check_status(resp)
            .await?
            .json::<WorkflowsResponse>()
            .await
            .context("failed to deserialize WorkflowsResponse")
    }

    /// GET /workflow/{workflow-id}/job
    pub async fn get_jobs_for_workflow(
        &self,
        workflow_id: &str,
    ) -> Result<WorkflowJobsResponse> {
        let url = format!("{}/workflow/{}/job", self.base_url, workflow_id);
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET CircleCI workflow jobs failed")?;
        Self::check_status(resp)
            .await?
            .json::<WorkflowJobsResponse>()
            .await
            .context("failed to deserialize WorkflowJobsResponse")
    }

    /// POST /workflow/{workflow-id}/rerun with {"enable_ssh": false, "from_failed": true}
    pub async fn rerun_workflow_from_failed(&self, workflow_id: &str) -> Result<()> {
        #[derive(Serialize)]
        struct RerunBody {
            enable_ssh: bool,
            from_failed: bool,
        }

        let url = format!("{}/workflow/{}/rerun", self.base_url, workflow_id);
        let body = RerunBody {
            enable_ssh: false,
            from_failed: true,
        };
        let resp = self
            .post_json_with_retry(&url, &body)
            .await
            .context("POST CircleCI workflow rerun failed")?;
        Self::check_status(resp).await?;
        Ok(())
    }

    /// GET /api/v1.1/project/github/{org}/{repo}/{job_number}
    /// For each failed action, fetches its output_url (pre-signed S3, no auth header needed).
    /// Returns a list of (label, output) pairs for failed actions only.
    pub async fn get_job_output(
        &self,
        org: &str,
        repo: &str,
        job_number: u64,
    ) -> Result<Vec<(String, String)>> {
        let url = format!(
            "{}/project/github/{}/{}/{}",
            self.base_url_v1, org, repo, job_number
        );
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET CircleCI job details failed")?;
        let details: JobDetails = Self::check_status(resp)
            .await?
            .json::<JobDetails>()
            .await
            .context("failed to deserialize JobDetails")?;

        let mut steps_output: Vec<(String, String)> = Vec::new();
        for step in &details.steps {
            for action in &step.actions {
                if action.failed != Some(true) {
                    continue;
                }
                let label = action
                    .name
                    .as_deref()
                    .unwrap_or_else(|| action.bash_command.as_deref().unwrap_or(&step.name))
                    .to_string();
                let output_url = match action.output_url.as_deref() {
                    Some(u) => u,
                    None => continue,
                };
                let resp = self
                    .client
                    .get(output_url)
                    .send()
                    .await
                    .with_context(|| format!("GET step output failed for step '{}'", step.name))?;
                let mut output = String::new();
                if resp.status().is_success() {
                    let entries: Vec<JobOutputEntry> = resp
                        .json::<Vec<JobOutputEntry>>()
                        .await
                        .context("failed to deserialize step output entries")?;
                    for entry in entries {
                        output.push_str(&entry.message);
                    }
                }
                steps_output.push((label, output));
            }
        }
        Ok(steps_output)
    }
}
