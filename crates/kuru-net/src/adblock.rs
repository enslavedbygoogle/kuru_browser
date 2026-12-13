use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::RwLock;
use adblock::lists::{FilterFormat, ParseOptions};
use adblock::request::Request;
use adblock::{Engine, FilterSet};
use kuru_core::TabId;
use crate::NetError;

/// Fixed EasyList / ABP `||domain^` filter list for Kuru Shield:
/// tracker, popunder, and ad-network domains.
/// Uses `||domain^` boundary syntax so both subdomains and bare root domains match accurately.
pub const DEFAULT_PRIVACY_FILTER_RULES: &[&str] = &[
    "||doubleclick.net^",
    "||google-analytics.com^",
    "||googlesyndication.com^",
    "||pagead2.googlesyndication.com^",
    "||adservice.google.com^",
    "||adnxs.com^",
    "||criteo.com^",
    "||taboola.com^",
    "||outbrain.com^",
    "||scorecardresearch.com^",
    "||quantserve.com^",
    "||advertising.com^",
    "||popads.net^",
    "||popcash.net^",
    "||propellerads.com^",
    "||adroll.com^",
    "||hotjar.com^",
    "||clarity.ms^",
    "||amazon-adsystem.com^",
    "||facebook.net/en_US/fbevents.js$script",
    "||chartbeat.com^",
    "||zedo.com^",
    "||media.net^",
    "||exponential.com^",
    "||exoclick.com^",
    "||juicyads.com^",
    "||trafficjunky.com^",
    "||trafficfactory.biz^",
    "||adxad.com^",
    "||clickadu.com^",
    "||hilltopads.com^",
    "||adsterra.com^",
    "||monetag.com^",
    "||yadro.ru^",
    "||adfox.ru^",
    "||mgid.com^",
    "||revcontent.com^",
    "||infolinks.com^",
    "||operagx.com^",
    "||opera-gx.com^",
];

/// Result of evaluating a network request against the Kuru adblock engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdBlockDecision {
    pub matched: bool,
    pub filter: Option<String>,
    pub total_tab_blocked: u64,
}

/// Thread-safe wrapper around Kuru Shield's adblock engine with tab-scoped counters.
pub struct AdBlockEngine {
    engine: RwLock<Engine>,
    total_blocked: AtomicU64,
    loaded_rules: AtomicUsize,
    tab_counters: RwLock<HashMap<TabId, u64>>,
}

impl AdBlockEngine {
    /// Initialize pre-loaded with fixed `||domain^` baseline privacy & tracker filter rules.
    pub fn new() -> Self {
        let mut filter_set = FilterSet::new(true);
        let parse_opts = ParseOptions {
            format: FilterFormat::Standard,
            ..Default::default()
        };

        for &rule in DEFAULT_PRIVACY_FILTER_RULES {
            filter_set.add_filter_list(rule.to_string(), parse_opts);
        }

        let engine = Engine::new_with_filter_set(filter_set);
        Self {
            engine: RwLock::new(engine),
            total_blocked: AtomicU64::new(0),
            loaded_rules: AtomicUsize::new(DEFAULT_PRIVACY_FILTER_RULES.len()),
            tab_counters: RwLock::new(HashMap::new()),
        }
    }

    /// Initialize from an immutable zero-copy memory-mapped `rkyv` newline-delimited rule blob.
    pub fn from_rule_blob(blob: &[u8]) -> Result<Self, NetError> {
        let text = std::str::from_utf8(blob)
            .map_err(|e| NetError::AdBlock(format!("Invalid UTF-8 rule blob: {e}")))?;
        let mut filter_set = FilterSet::new(true);
        let parse_opts = ParseOptions {
            format: FilterFormat::Standard,
            ..Default::default()
        };

        let mut count = 0usize;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('!') {
                continue;
            }
            filter_set.add_filter_list(trimmed.to_string(), parse_opts);
            count += 1;
        }

        let engine = Engine::new_with_filter_set(filter_set);
        Ok(Self {
            engine: RwLock::new(engine),
            total_blocked: AtomicU64::new(0),
            loaded_rules: AtomicUsize::new(count),
            tab_counters: RwLock::new(HashMap::new()),
        })
    }

    /// Returns the number of top-level rules loaded into the active filter set.
    pub fn rule_count(&self) -> usize {
        self.loaded_rules.load(Ordering::Relaxed)
    }

    /// Load EasyList / ABP formatted filter rules into the engine.
    pub fn add_filter_rules(&self, rules: &[String]) -> Result<(), NetError> {
        let mut filter_set = FilterSet::new(true);
        let parse_opts = ParseOptions {
            format: FilterFormat::Standard,
            ..Default::default()
        };

        for rule in rules {
            filter_set.add_filter_list(rule.clone(), parse_opts);
        }

        let new_engine = Engine::new_with_filter_set(filter_set);
        let mut guard = self
            .engine
            .write()
            .map_err(|e| NetError::AdBlock(e.to_string()))?;
        *guard = new_engine;
        self.loaded_rules.store(rules.len(), Ordering::Relaxed);
        Ok(())
    }

    /// Check an outgoing network request against the filter rules.
    pub fn check_request(
        &self,
        tab_id: TabId,
        url: &str,
        source_url: &str,
        req_type: &str,
    ) -> Result<AdBlockDecision, NetError> {
        let request = Request::new(url, source_url, req_type, "GET")
            .map_err(|e| NetError::AdBlock(format!("Invalid adblock request: {e:?}")))?;

        let guard = self
            .engine
            .read()
            .map_err(|e| NetError::AdBlock(e.to_string()))?;
        let blocker_result = guard.check_network_request(&request);

        if blocker_result.should_block() {
            self.total_blocked.fetch_add(1, Ordering::Relaxed);
            let mut tab_guard = self
                .tab_counters
                .write()
                .map_err(|e| NetError::AdBlock(e.to_string()))?;
            let count = tab_guard.entry(tab_id).or_insert(0);
            *count += 1;
            let total_tab_blocked = *count;

            Ok(AdBlockDecision {
                matched: true,
                filter: blocker_result.filter.map(|f| f.to_string()),
                total_tab_blocked,
            })
        } else {
            let tab_guard = self
                .tab_counters
                .read()
                .map_err(|e| NetError::AdBlock(e.to_string()))?;
            let total_tab_blocked = tab_guard.get(&tab_id).copied().unwrap_or(0);

            Ok(AdBlockDecision {
                matched: false,
                filter: None,
                total_tab_blocked,
            })
        }
    }

    pub fn total_blocked(&self) -> u64 {
        self.total_blocked.load(Ordering::Relaxed)
    }

    pub fn tab_blocked(&self, tab_id: TabId) -> u64 {
        self.tab_counters
            .read()
            .ok()
            .and_then(|c| c.get(&tab_id).copied())
            .unwrap_or(0)
    }

    pub fn reset_tab(&self, tab_id: TabId) {
        if let Ok(mut guard) = self.tab_counters.write() {
            guard.remove(&tab_id);
        }
    }
}

impl Default for AdBlockEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_preloaded_rules_block_subdomains_and_root_domains() {
        let engine = AdBlockEngine::new();
        assert_eq!(engine.rule_count(), DEFAULT_PRIVACY_FILTER_RULES.len());

        let tab = TabId::new();

        // Bare root domain AND subdomain must both match cleanly (fixing regex dot-prefix gap)
        let root_hit = engine
            .check_request(tab, "https://doubleclick.net/ad.js", "https://example.com", "script")
            .unwrap();
        assert!(root_hit.matched);

        let sub_hit = engine
            .check_request(tab, "https://ad.doubleclick.net/ad.js", "https://example.com", "script")
            .unwrap();
        assert!(sub_hit.matched);

        let exo_hit = engine
            .check_request(tab, "https://cdn.exoclick.com/pop.js", "https://example.com", "script")
            .unwrap();
        assert!(exo_hit.matched);

        let benign = engine
            .check_request(tab, "https://example.com/main.js", "https://example.com", "script")
            .unwrap();
        assert!(!benign.matched);
        assert_eq!(benign.total_tab_blocked, 3);
    }

    #[test]
    fn test_adblock_rule_blocking_and_counting() {
        let engine = AdBlockEngine::new();
        let tab = TabId::new();

        let rules = vec!["||doubleclick.net^".to_string(), "||adservice.google.com^".to_string()];
        engine.add_filter_rules(&rules).unwrap();

        let check1 = engine.check_request(tab, "https://doubleclick.net/ad.js", "https://example.com", "script").unwrap();
        assert!(check1.matched);
        assert_eq!(check1.total_tab_blocked, 1);
        assert_eq!(engine.total_blocked(), 1);

        let check2 = engine.check_request(tab, "https://example.com/main.js", "https://example.com", "script").unwrap();
        assert!(!check2.matched);
        assert_eq!(check2.total_tab_blocked, 1);
    }

    #[test]
    fn test_adblock_from_rkyv_rule_blob() {
        let blob = DEFAULT_PRIVACY_FILTER_RULES.join("\n");
        let engine = AdBlockEngine::from_rule_blob(blob.as_bytes()).unwrap();
        assert_eq!(engine.rule_count(), DEFAULT_PRIVACY_FILTER_RULES.len());
        let tab = TabId::new();
        assert!(
            engine
                .check_request(tab, "https://popads.net/pop.js", "https://example.com", "script")
                .unwrap()
                .matched
        );
    }
}
