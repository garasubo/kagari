use std::{collections::BTreeSet, time::Duration};

use crate::github::checks::Check;

pub fn print_watch_snapshot(target: &str, sha: &str, checks: &[Check], poll: Duration) {
    let completed = checks.iter().filter(|check| check.is_completed()).count();
    let running = checks.iter().filter(|check| check.is_running()).count();
    let failures = checks.iter().filter(|check| check.is_failure()).count();
    let short_sha = short_sha(sha);

    println!(
        "{target} sha={short_sha} completed={completed}/{} running={running} failures={failures} next_poll={}s",
        checks.len(),
        poll.as_secs()
    );
}

pub fn print_sha_change(target: &str, sha: &str) {
    println!("{target} now watching sha={}", short_sha(sha));
}

pub fn print_rerun_started_actions(run_id: u64, check_name: &str) {
    println!("RERUN actions run_id={run_id} check=\"{check_name}\"");
}

pub fn print_rerun_planned_actions(run_id: u64, check_name: &str) {
    println!("DRY-RUN actions run_id={run_id} check=\"{check_name}\"");
}

pub fn print_rerun_started_circleci(workflow_id: &str, check_name: &str) {
    println!("RERUN circleci workflow_id={workflow_id} check=\"{check_name}\"");
}

pub fn print_rerun_planned_circleci(workflow_id: &str, check_name: &str) {
    println!("DRY-RUN circleci workflow_id={workflow_id} check=\"{check_name}\"");
}

pub fn print_green(target: &str, sha: &str) {
    println!("{target} sha={} CI GREEN", short_sha(sha));
}

pub fn print_successful_links(urls: &[String]) {
    print_link_section("successful CI links", urls);
}

pub fn print_give_up(
    target: &str,
    sha: &str,
    failures: &[String],
    failure_urls: &[String],
    reason: &str,
) {
    println!("{target} sha={} GIVE UP: {reason}", short_sha(sha));
    if !failures.is_empty() {
        println!("failed checks: {}", failures.join(", "));
    }
    print_link_section("failed CI links", failure_urls);
}

pub fn print_circleci_step_log(job_name: &str, step_label: &str, log: &str) {
    println!("--- job: {job_name} / step: {step_label} ---");
    for line in log.lines() {
        println!("{line}");
    }
}

pub fn print_job_log(job_name: &str, log: &str) {
    const MAX_LINES: usize = 100;
    let lines: Vec<&str> = log.lines().collect();
    let total = lines.len();
    let shown = &lines[total.saturating_sub(MAX_LINES)..];

    println!("--- job: {job_name} ---");
    if total > MAX_LINES {
        println!("[showing last {MAX_LINES} of {total} lines]");
    }
    for line in shown {
        // Strip leading GitHub Actions timestamp prefix: "YYYY-MM-DDTHH:MM:SS.0000000Z "
        // This prefix is exactly 29 characters, ending with a space.
        let content = if line.len() > 29 && line.as_bytes()[28] == b'Z' {
            &line[29..]
        } else {
            line
        };
        println!("{content}");
    }
}

fn print_link_section(label: &str, urls: &[String]) {
    for line in format_link_section(label, urls) {
        println!("{line}");
    }
}

fn format_link_section(label: &str, urls: &[String]) -> Vec<String> {
    let unique_urls = dedupe_urls(urls);
    if unique_urls.is_empty() {
        return Vec::new();
    }

    let mut lines = Vec::with_capacity(unique_urls.len() + 1);
    lines.push(format!("{label}:"));
    lines.extend(unique_urls);
    lines
}

fn dedupe_urls(urls: &[String]) -> Vec<String> {
    let unique = urls
        .iter()
        .filter(|url| !url.is_empty())
        .cloned()
        .collect::<BTreeSet<_>>();
    unique.into_iter().collect()
}

fn short_sha(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

#[cfg(test)]
mod tests {
    use super::{format_link_section, short_sha};

    #[test]
    fn shortens_long_sha() {
        assert_eq!(short_sha("0123456789abcdef"), "0123456");
    }

    #[test]
    fn leaves_short_sha_unchanged() {
        assert_eq!(short_sha("abc"), "abc");
    }

    #[test]
    fn omits_link_section_when_urls_are_empty() {
        assert!(format_link_section("successful CI links", &[]).is_empty());
    }

    #[test]
    fn formats_links_in_stable_deduped_order() {
        let lines = format_link_section(
            "failed CI links",
            &[
                "https://example.com/b".to_string(),
                "https://example.com/a".to_string(),
                "https://example.com/b".to_string(),
            ],
        );

        assert_eq!(
            lines,
            vec![
                "failed CI links:".to_string(),
                "https://example.com/a".to_string(),
                "https://example.com/b".to_string(),
            ]
        );
    }
}
