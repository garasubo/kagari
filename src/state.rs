use std::collections::HashMap;

use crate::github::checks::{Check, Provider};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct CheckKey {
    provider: Provider,
    name: String,
}

#[derive(Debug, Default)]
pub struct RerunState {
    active_sha: Option<String>,
    total_reruns: usize,
    per_check: HashMap<CheckKey, usize>,
}

impl RerunState {
    pub fn reset_if_new_sha(&mut self, sha: &str) -> bool {
        if self.active_sha.as_deref() == Some(sha) {
            return false;
        }

        self.active_sha = Some(sha.to_string());
        self.total_reruns = 0;
        self.per_check.clear();
        true
    }

    pub fn total_reruns(&self) -> usize {
        self.total_reruns
    }

    pub fn reruns_for(&self, check: &Check) -> usize {
        let key = CheckKey::from(check);
        self.per_check.get(&key).copied().unwrap_or(0)
    }

    pub fn record_rerun(&mut self, check: &Check) {
        let key = CheckKey::from(check);
        *self.per_check.entry(key).or_insert(0) += 1;
        self.total_reruns += 1;
    }
}

impl From<&Check> for CheckKey {
    fn from(check: &Check) -> Self {
        Self {
            provider: check.provider.clone(),
            name: check.name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::github::checks::{Check, CheckStatus, Conclusion, Provider};

    use super::RerunState;

    fn sample_check(name: &str) -> Check {
        Check {
            provider: Provider::Actions,
            name: name.to_string(),
            status: CheckStatus::Completed,
            conclusion: Some(Conclusion::Failure),
            details_url: None,
            started_at: None,
            completed_at: None,
        }
    }

    #[test]
    fn tracks_counts_per_check_and_total() {
        let check = sample_check("test");
        let mut state = RerunState::default();

        state.reset_if_new_sha("abc");
        state.record_rerun(&check);
        state.record_rerun(&check);

        assert_eq!(state.reruns_for(&check), 2);
        assert_eq!(state.total_reruns(), 2);
    }

    #[test]
    fn resets_counts_when_sha_changes() {
        let check = sample_check("test");
        let mut state = RerunState::default();

        state.reset_if_new_sha("abc");
        state.record_rerun(&check);
        assert!(state.reset_if_new_sha("def"));
        assert_eq!(state.reruns_for(&check), 0);
        assert_eq!(state.total_reruns(), 0);
    }
}
