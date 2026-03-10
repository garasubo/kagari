use anyhow::Result;

use super::api::CircleCiClient;

/// Builds the CircleCI project slug for a GitHub repository.
/// e.g. "gh/myorg/myrepo"
pub fn build_project_slug(org: &str, repo: &str) -> String {
    format!("gh/{}/{}", org, repo)
}

/// Extracts a workflow UUID from app.circleci.com new-format URLs.
///
/// Handles:
///   https://app.circleci.com/pipelines/github/{org}/{repo}/{n}/workflows/{uuid}
///   https://app.circleci.com/pipelines/github/{org}/{repo}/{n}/workflows/{uuid}/jobs/{n}
///
/// Returns None for old-format or non-matching URLs.
pub fn extract_workflow_id_from_url(url: &str) -> Option<String> {
    let workflows_marker = "/workflows/";
    let pos = url.find(workflows_marker)?;
    let after = &url[pos + workflows_marker.len()..];
    // Take the segment up to the next '/' or end of string
    let id = after.split('/').next()?;
    // remove any query parameters
    let id = id.split('?').next()?;
    // A UUID is 36 characters: 8-4-4-4-12 with hyphens
    if id.len() == 36 && id.chars().filter(|&c| c == '-').count() == 4 {
        Some(id.to_string())
    } else {
        None
    }
}

/// Resolves workflow IDs by searching CircleCI pipelines for the given SHA.
///
/// Searches pipelines for `project_slug` (optionally filtered by `branch`),
/// and returns workflow IDs of all non-successful workflows whose pipeline
/// has vcs.revision == sha.
pub async fn resolve_workflow_ids_by_sha(
    client: &CircleCiClient,
    project_slug: &str,
    sha: &str,
    branch: Option<&str>,
) -> Result<Vec<String>> {
    let pipelines = client
        .get_pipelines_for_project(project_slug, branch)
        .await?;

    let matching_pipeline_ids: Vec<String> = pipelines
        .items
        .into_iter()
        .filter(|p| {
            p.vcs
                .as_ref()
                .map(|v| v.revision.as_str() == sha)
                .unwrap_or(false)
        })
        .map(|p| p.id)
        .collect();

    let mut workflow_ids = Vec::new();
    for pipeline_id in matching_pipeline_ids {
        let workflows = client.get_workflows_for_pipeline(&pipeline_id).await?;
        for wf in workflows.items {
            if wf.status != "success" {
                workflow_ids.push(wf.id);
            }
        }
    }

    // Deduplicate
    workflow_ids.sort();
    workflow_ids.dedup();
    Ok(workflow_ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_workflow_id_from_new_format_url() {
        let url = "https://app.circleci.com/pipelines/github/org/repo/42/workflows/a1b2c3d4-e5f6-7890-abcd-ef1234567890";
        assert_eq!(
            extract_workflow_id_from_url(url),
            Some("a1b2c3d4-e5f6-7890-abcd-ef1234567890".to_string())
        );
    }

    #[test]
    fn extracts_workflow_id_from_url_with_job_suffix() {
        let url = "https://app.circleci.com/pipelines/github/org/repo/42/workflows/a1b2c3d4-e5f6-7890-abcd-ef1234567890/jobs/100";
        assert_eq!(
            extract_workflow_id_from_url(url),
            Some("a1b2c3d4-e5f6-7890-abcd-ef1234567890".to_string())
        );
    }

    #[test]
    fn returns_none_workflow_id_for_old_format_url() {
        let url = "https://circleci.com/gh/org/repo/100?utm_campaign=vcs-integration-link";
        assert_eq!(extract_workflow_id_from_url(url), None);
    }

    #[test]
    fn builds_project_slug() {
        assert_eq!(build_project_slug("myorg", "myrepo"), "gh/myorg/myrepo");
    }
}
