//! Unified URL tracking-parameter sanitizer (standard + zero-fragmentation bump arena).

use bumpalo::collections::Vec as BumpVec;
use bumpalo::Bump;
use url::Url;

/// Set of known tracking/surveillance query parameters to strip from navigation URLs.
pub const TRACKING_PARAMS: &[&str] = &[
    "utm_source",
    "utm_medium",
    "utm_campaign",
    "utm_term",
    "utm_content",
    "utm_cid",
    "utm_reader",
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "msclkid",
    "mc_eid",
    "igshid",
    "yclid",
    "_hsenc",
    "_hsmi",
    "si",
    "feature",
];

/// Strip marketing and telemetry tracking parameters from a URL while preserving legitimate queries.
pub fn sanitize_url(raw_url: &str) -> String {
    let Ok(mut parsed) = Url::parse(raw_url) else {
        return raw_url.to_string();
    };

    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(key, _)| !TRACKING_PARAMS.contains(&key.to_lowercase().as_str()))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    if pairs.is_empty() {
        parsed.set_query(None);
    } else {
        parsed.query_pairs_mut().clear().extend_pairs(pairs);
    }

    parsed.to_string()
}

/// Zero-fragmentation per-request URL tracking-parameter scrubber backed by `bumpalo`.
pub struct RequestScratchArena {
    arena: Bump,
}

impl RequestScratchArena {
    pub fn new() -> Self {
        Self {
            arena: Bump::with_capacity(16 * 1024),
        }
    }

    pub fn strip_tracking_params(
        &mut self,
        raw_url: &str,
        blocked_keys: &[&str],
    ) -> Option<String> {
        let (base, query) = raw_url.split_once('?')?;
        let (query_part, fragment) = match query.split_once('#') {
            Some((q, f)) => (q, Some(f)),
            None => (query, None),
        };

        let result = {
            let mut kept: BumpVec<&str> = BumpVec::new_in(&self.arena);
            let mut removed_any = false;

            for pair in query_part.split('&') {
                if pair.is_empty() {
                    continue;
                }
                let key = pair.split_once('=').map_or(pair, |(k, _)| k);
                let is_tracker = key.starts_with("utm_")
                    || blocked_keys.iter().any(|b| b.eq_ignore_ascii_case(key));
                if is_tracker {
                    removed_any = true;
                } else {
                    kept.push(pair);
                }
            }

            if removed_any {
                let mut out = String::with_capacity(raw_url.len());
                out.push_str(base);
                if !kept.is_empty() {
                    out.push('?');
                    for (idx, pair) in kept.iter().enumerate() {
                        if idx > 0 {
                            out.push('&');
                        }
                        out.push_str(pair);
                    }
                }
                if let Some(frag) = fragment {
                    out.push('#');
                    out.push_str(frag);
                }
                Some(out)
            } else {
                None
            }
        };

        self.arena.reset();
        result
    }
}

impl Default for RequestScratchArena {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tracking_params_stripped() {
        let dirty = "https://example.com/search?q=rust&utm_source=twitter&fbclid=12345#overview";
        let clean = sanitize_url(dirty);
        assert_eq!(clean, "https://example.com/search?q=rust#overview");
    }

    #[test]
    fn test_clean_url_untouched() {
        let clean_in = "https://example.com/docs?page=2#section";
        let clean_out = sanitize_url(clean_in);
        assert_eq!(clean_out, clean_in);
    }

    #[test]
    fn test_strip_tracking_params_arena() {
        let mut arena = RequestScratchArena::new();
        let url = "https://example.com/item?id=123&utm_source=twitter&fbclid=XYZ#review";
        let cleaned = arena
            .strip_tracking_params(url, &["fbclid"])
            .expect("should strip");
        assert_eq!(cleaned, "https://example.com/item?id=123#review");

        let clean_url = "https://example.com/item?id=123#review";
        assert!(arena.strip_tracking_params(clean_url, &["fbclid"]).is_none());
    }
}
