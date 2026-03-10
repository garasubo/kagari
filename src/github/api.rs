use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::{Client, Method, Response};
use tokio::time::sleep;

use super::model::{ActionsRunsResponse, CheckRunsResponse, JobsResponse, PullRequest};

fn is_transient_error(err: &reqwest::Error) -> bool {
    err.is_request() || err.is_connect() || err.is_timeout()
}

pub struct GitHubClient {
    client: Client,
    token: String,
    base_url: String,
}

impl GitHubClient {
    pub fn new(token: String) -> Result<Self> {
        let client = Client::builder()
            .user_agent("kagari/0.1.0")
            .build()
            .context("failed to build HTTP client")?;
        Ok(Self {
            client,
            token,
            base_url: "https://api.github.com".to_string(),
        })
    }

    fn base_request(&self, method: Method, url: &str) -> reqwest::RequestBuilder {
        self.client
            .request(method, url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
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

    /// Check response status and include the response body in the error message.
    async fn check_status(resp: Response) -> Result<Response> {
        let status = resp.status();
        if status.is_client_error() || status.is_server_error() {
            let url = resp.url().to_string();
            let body = resp.text().await.unwrap_or_default();
            bail!("GitHub API error {status} for {url}\n  {body}");
        }
        Ok(resp)
    }

    pub async fn get_pull_request(
        &self,
        owner: &str,
        repo: &str,
        pr_number: u64,
    ) -> Result<PullRequest> {
        let url = format!(
            "{}/repos/{}/{}/pulls/{}",
            self.base_url, owner, repo, pr_number
        );
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET pull request failed")?;
        Self::check_status(resp)
            .await?
            .json::<PullRequest>()
            .await
            .context("failed to deserialize PullRequest")
    }

    pub async fn get_check_runs(
        &self,
        owner: &str,
        repo: &str,
        sha: &str,
    ) -> Result<CheckRunsResponse> {
        let url = format!(
            "{}/repos/{}/{}/commits/{}/check-runs?per_page=100",
            self.base_url, owner, repo, sha
        );
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET check-runs failed")?;
        Self::check_status(resp)
            .await?
            .json::<CheckRunsResponse>()
            .await
            .context("failed to deserialize CheckRunsResponse")
    }

    pub async fn get_actions_runs_by_head_sha(
        &self,
        owner: &str,
        repo: &str,
        sha: &str,
    ) -> Result<ActionsRunsResponse> {
        let url = format!(
            "{}/repos/{}/{}/actions/runs?head_sha={}&per_page=100",
            self.base_url, owner, repo, sha
        );
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET actions runs failed")?;
        Self::check_status(resp)
            .await?
            .json::<ActionsRunsResponse>()
            .await
            .context("failed to deserialize ActionsRunsResponse")
    }

    pub async fn get_run_jobs(&self, owner: &str, repo: &str, run_id: u64) -> Result<JobsResponse> {
        let url = format!(
            "{}/repos/{}/{}/actions/runs/{}/jobs?per_page=100",
            self.base_url, owner, repo, run_id
        );
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET run jobs failed")?;
        Self::check_status(resp)
            .await?
            .json::<JobsResponse>()
            .await
            .context("failed to deserialize JobsResponse")
    }

    pub async fn get_job_logs(&self, owner: &str, repo: &str, job_id: u64) -> Result<String> {
        let url = format!(
            "{}/repos/{}/{}/actions/jobs/{}/logs",
            self.base_url, owner, repo, job_id
        );
        let resp = self
            .send_with_retry(Method::GET, &url)
            .await
            .context("GET job logs failed")?;
        Self::check_status(resp)
            .await?
            .text()
            .await
            .context("failed to read job logs response body")
    }

    pub async fn rerun_failed_jobs(&self, owner: &str, repo: &str, run_id: u64) -> Result<()> {
        let url = format!(
            "{}/repos/{}/{}/actions/runs/{}/rerun-failed-jobs",
            self.base_url, owner, repo, run_id
        );
        let resp = self
            .send_with_retry(Method::POST, &url)
            .await
            .context("POST rerun failed jobs failed")?;
        Self::check_status(resp).await?;
        Ok(())
    }
}
