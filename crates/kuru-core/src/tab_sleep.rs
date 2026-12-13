//! crates/kuru-core/src/tab_sleep.rs
//! Real Private Commit reduction policy: selects idle background WebViews for disposal.

use crate::ids::TabId;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct TabActivityRecord {
    pub tab_id: TabId,
    pub last_active: Instant,
    pub is_active: bool,
    pub is_pinned: bool,
    pub is_playing_audio: bool,
    pub is_discarded: bool,
}

pub struct IdleTabDiscardPolicy {
    pub idle_timeout: Duration,
    pub emergency_timeout: Duration,
}

impl Default for IdleTabDiscardPolicy {
    fn default() -> Self {
        Self {
            idle_timeout: Duration::from_secs(15 * 60),
            emergency_timeout: Duration::from_secs(60),
        }
    }
}

impl IdleTabDiscardPolicy {
    pub fn select_discard_candidates(
        &self,
        tabs: &[TabActivityRecord],
        under_memory_pressure: bool,
        now: Instant,
    ) -> Vec<TabId> {
        let threshold = if under_memory_pressure {
            self.emergency_timeout
        } else {
            self.idle_timeout
        };

        tabs.iter()
            .filter(|t| {
                !t.is_active
                    && !t.is_pinned
                    && !t.is_playing_audio
                    && !t.is_discarded
                    && now.saturating_duration_since(t.last_active) >= threshold
            })
            .map(|t| t.tab_id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tab_discard_policy() {
        let policy = IdleTabDiscardPolicy::default();
        let now = Instant::now();
        let tab1 = TabId::new();
        let tab2 = TabId::new();

        let records = vec![
            TabActivityRecord {
                tab_id: tab1,
                last_active: now - Duration::from_secs(20 * 60),
                is_active: false,
                is_pinned: false,
                is_playing_audio: false,
                is_discarded: false,
            },
            TabActivityRecord {
                tab_id: tab2,
                last_active: now - Duration::from_secs(5 * 60),
                is_active: true,
                is_pinned: false,
                is_playing_audio: false,
                is_discarded: false,
            },
        ];

        let to_discard = policy.select_discard_candidates(&records, false, now);
        assert_eq!(to_discard, vec![tab1]);
    }
}
