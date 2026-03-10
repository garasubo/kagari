use anyhow::{Context, Result, bail};
use reqwest::{Client, Response};

use super::model::{ActionsRunsResponse, CheckRunsResponse, PullRequest};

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
            .client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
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
            .client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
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
            .client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .context("GET actions runs failed")?;
        Self::check_status(resp)
            .await?
            .json::<ActionsRunsResponse>()
            .await
            .context("failed to deserialize ActionsRunsResponse")
    }

    pub async fn rerun_failed_jobs(&self, owner: &str, repo: &str, run_id: u64) -> Result<()> {
        let url = format!(
            "{}/repos/{}/{}/actions/runs/{}/rerun-failed-jobs",
            self.base_url, owner, repo, run_id
        );
        let resp = self
            .client
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .context("POST rerun failed jobs failed")?;
        Self::check_status(resp).await?;
        Ok(())
    }
}
