use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

const DEFAULT_CONFIG_PATH: &str = ".kagari.toml";

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    github: Option<GitHubConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct GitHubConfig {
    repository: Option<String>,
}

pub fn resolve_repository(cli_repo: Option<&str>, config_path: Option<&str>) -> Result<String> {
    if let Some(repo) = cli_repo {
        validate_repository(repo)?;
        return Ok(repo.to_string());
    }

    let loaded = load_config(config_path)?;
    if let Some(repo) = loaded.github.and_then(|github| github.repository) {
        validate_repository(&repo)?;
        return Ok(repo);
    }

    let source = config_path.unwrap_or(DEFAULT_CONFIG_PATH);
    bail!(
        "repository is required: pass <owner/repo> on CLI or set github.repository in {}",
        source
    )
}

fn load_config(config_path: Option<&str>) -> Result<ConfigFile> {
    let path = match config_path {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(DEFAULT_CONFIG_PATH),
    };

    if !path.exists() {
        if config_path.is_some() {
            bail!("config file not found: {}", path.display());
        }
        return Ok(ConfigFile::default());
    }

    let raw = fs::read_to_string(&path)
        .with_context(|| format!("failed to read config file {}", path.display()))?;
    toml::from_str::<ConfigFile>(&raw)
        .with_context(|| format!("failed to parse TOML config {}", path.display()))
}

fn validate_repository(repo: &str) -> Result<()> {
    let (owner, name) = repo
        .split_once('/')
        .context("invalid repository format: expected owner/repo")?;
    if owner.is_empty() || name.is_empty() || name.contains('/') {
        bail!("invalid repository format '{}': expected owner/repo", repo);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{load_config, resolve_repository, validate_repository};

    fn make_temp_file(contents: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("kagari-config-{}.toml", nanos));
        fs::write(&path, contents).expect("failed to write temp config");
        path.to_string_lossy().to_string()
    }

    #[test]
    fn cli_repo_takes_precedence_over_config() {
        let path = make_temp_file(
            r#"
[github]
repository = "from-config/example"
"#,
        );

        let repo =
            resolve_repository(Some("from-cli/example"), Some(&path)).expect("should resolve");
        assert_eq!(repo, "from-cli/example");
    }

    #[test]
    fn loads_repo_from_config_when_cli_repo_missing() {
        let path = make_temp_file(
            r#"
[github]
repository = "owner/repo"
"#,
        );

        let repo = resolve_repository(None, Some(&path)).expect("should resolve");
        assert_eq!(repo, "owner/repo");
    }

    #[test]
    fn errors_when_repo_missing_everywhere() {
        let err = resolve_repository(None, None).expect_err("missing repository should error");
        assert!(err.to_string().contains("repository is required"));
    }

    #[test]
    fn rejects_invalid_repository_format() {
        let path = make_temp_file(
            r#"
[github]
repository = "owner/repo/extra"
"#,
        );

        let err = resolve_repository(None, Some(&path)).expect_err("invalid repository");
        assert!(err.to_string().contains("invalid repository format"));
        assert!(validate_repository("owner/repo").is_ok());
    }

    #[test]
    fn default_path_missing_is_not_parse_error() {
        let config = load_config(None).expect("missing default config should be allowed");
        assert!(config.github.is_none());
    }

    #[test]
    fn explicit_missing_config_path_errors() {
        let err = resolve_repository(None, Some("definitely-missing.toml"))
            .expect_err("missing explicit config should error");
        assert!(err.to_string().contains("config file not found"));
    }
}
