use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

const DEFAULT_CONFIG_PATH: &str = ".kagari.toml";
const DEFAULT_MAX_RERUNS_PER_CHECK: usize = 2;
const DEFAULT_MAX_TOTAL_RERUNS: usize = 3;
const DEFAULT_POLL_SECS: u64 = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSettings {
    pub max_reruns_per_check: usize,
    pub max_total_reruns: usize,
    pub poll: Duration,
    pub dry_run: bool,
    pub fetch_logs: bool,
}

impl Default for WatchSettings {
    fn default() -> Self {
        Self {
            max_reruns_per_check: DEFAULT_MAX_RERUNS_PER_CHECK,
            max_total_reruns: DEFAULT_MAX_TOTAL_RERUNS,
            poll: Duration::from_secs(DEFAULT_POLL_SECS),
            dry_run: false,
            fetch_logs: true,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct ConfigFile {
    github: Option<GitHubConfig>,
    watch: Option<WatchConfig>,
}

#[derive(Debug, Deserialize, Default)]
struct GitHubConfig {
    repository: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct WatchConfig {
    max_reruns_per_check: Option<usize>,
    max_total_reruns: Option<usize>,
    poll: Option<DurationValue>,
    dry_run: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum DurationValue {
    Seconds(u64),
    Text(String),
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

pub fn resolve_watch_settings(
    cli_max_reruns_per_check: Option<usize>,
    cli_max_total_reruns: Option<usize>,
    cli_poll_secs: Option<u64>,
    cli_dry_run: bool,
    cli_no_fetch_logs: bool,
    config_path: Option<&str>,
) -> Result<WatchSettings> {
    let loaded = load_config(config_path)?;
    let config_watch = loaded.watch;

    let max_reruns_per_check = cli_max_reruns_per_check
        .or_else(|| {
            config_watch
                .as_ref()
                .and_then(|watch| watch.max_reruns_per_check)
        })
        .unwrap_or(DEFAULT_MAX_RERUNS_PER_CHECK);
    let max_total_reruns = cli_max_total_reruns
        .or_else(|| {
            config_watch
                .as_ref()
                .and_then(|watch| watch.max_total_reruns)
        })
        .unwrap_or(DEFAULT_MAX_TOTAL_RERUNS);
    let poll = match cli_poll_secs {
        Some(secs) => Duration::from_secs(secs),
        None => config_watch
            .as_ref()
            .and_then(|watch| watch.poll.as_ref())
            .map(parse_duration_value)
            .transpose()?
            .unwrap_or_else(|| Duration::from_secs(DEFAULT_POLL_SECS)),
    };
    let dry_run = if cli_dry_run {
        true
    } else {
        config_watch
            .as_ref()
            .and_then(|watch| watch.dry_run)
            .unwrap_or(false)
    };

    Ok(WatchSettings {
        max_reruns_per_check,
        max_total_reruns,
        poll,
        dry_run,
        fetch_logs: !cli_no_fetch_logs,
    })
}

fn parse_duration_value(value: &DurationValue) -> Result<Duration> {
    match value {
        DurationValue::Seconds(secs) => Ok(Duration::from_secs(*secs)),
        DurationValue::Text(text) => parse_duration(text),
    }
}

fn parse_duration(input: &str) -> Result<Duration> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        bail!("duration cannot be empty");
    }

    let unit_start = trimmed
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let (number, unit) = trimmed.split_at(unit_start);
    let value = number
        .parse::<u64>()
        .with_context(|| format!("invalid duration '{}'", input))?;

    let seconds = match unit {
        "" | "s" => value,
        "m" => value * 60,
        "h" => value * 60 * 60,
        _ => bail!("unsupported duration unit '{}'", unit),
    };

    Ok(Duration::from_secs(seconds))
}

fn load_config(config_path: Option<&str>) -> Result<ConfigFile> {
    load_config_with_default(config_path, PathBuf::from(DEFAULT_CONFIG_PATH))
}

fn load_config_with_default(
    config_path: Option<&str>,
    default_path: PathBuf,
) -> Result<ConfigFile> {
    let path = match config_path {
        Some(path) => PathBuf::from(path),
        None => default_path,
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
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{
        load_config_with_default, parse_duration, resolve_repository, resolve_watch_settings,
    };

    fn make_temp_file(contents: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("kagari-config-{}.toml", nanos));
        fs::write(&path, contents).expect("failed to write temp config");
        path.to_string_lossy().to_string()
    }

    fn make_unique_missing_path() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time before epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "kagari-missing-config-{}-{}.toml",
            std::process::id(),
            nanos
        ))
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
        let missing = make_unique_missing_path();
        let err = resolve_repository(None, Some(missing.to_str().expect("utf-8 path")))
            .expect_err("missing repository should error");
        assert!(err.to_string().contains("config file not found"));
    }

    #[test]
    fn default_path_missing_is_not_parse_error() {
        let config = load_config_with_default(None, make_unique_missing_path())
            .expect("missing default config should be allowed");
        assert!(config.github.is_none());
    }

    #[test]
    fn explicit_missing_config_path_errors() {
        let missing_path = make_unique_missing_path();
        let missing = missing_path.to_string_lossy().to_string();
        let err = resolve_repository(None, Some(&missing))
            .expect_err("missing explicit config should error");
        assert!(err.to_string().contains("config file not found"));
    }

    #[test]
    fn resolves_watch_settings_with_cli_override() {
        let path = make_temp_file(
            r#"
[watch]
max_reruns_per_check = 5
max_total_reruns = 6
poll = "45s"
dry_run = false
"#,
        );

        let settings = resolve_watch_settings(Some(2), None, Some(10), true, false, Some(&path))
            .expect("should resolve");

        assert_eq!(settings.max_reruns_per_check, 2);
        assert_eq!(settings.max_total_reruns, 6);
        assert_eq!(settings.poll.as_secs(), 10);
        assert!(settings.dry_run);
    }

    #[test]
    fn resolves_watch_settings_from_config() {
        let path = make_temp_file(
            r#"
[watch]
max_reruns_per_check = 4
max_total_reruns = 7
poll = "2m"
dry_run = true
"#,
        );

        let settings = resolve_watch_settings(None, None, None, false, false, Some(&path))
            .expect("should resolve");

        assert_eq!(settings.max_reruns_per_check, 4);
        assert_eq!(settings.max_total_reruns, 7);
        assert_eq!(settings.poll.as_secs(), 120);
        assert!(settings.dry_run);
    }

    #[test]
    fn parses_duration_units() {
        assert_eq!(parse_duration("30").expect("seconds").as_secs(), 30);
        assert_eq!(parse_duration("30s").expect("seconds").as_secs(), 30);
        assert_eq!(parse_duration("5m").expect("minutes").as_secs(), 300);
        assert_eq!(parse_duration("1h").expect("hours").as_secs(), 3600);
    }
}
