use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use hickory_resolver::TokioResolver;
use serde::Deserialize;
use crate::NetError;

/// IP-literal DoH fallback endpoints usable STRICTLY for Direct tabs (never proxied tabs).
pub const IP_LITERAL_DOH_ENDPOINTS: &[&str] = &[
    "https://1.1.1.1/dns-query",
    "https://8.8.8.8/dns-query",
    "https://9.9.9.9/dns-query",
];

/// Provenance of a resolved IP set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsResolutionSource {
    DirectLiteral,
    HickorySystem,
    DohIpLiteral { endpoint: String },
}

/// Detailed DNS resolution result carrying resolver provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsResolutionResult {
    pub ips: Vec<IpAddr>,
    pub source: DnsResolutionSource,
}

#[derive(Debug, Deserialize)]
struct DohJsonResponse {
    #[serde(rename = "Answer")]
    answer: Option<Vec<DohJsonAnswer>>,
}

#[derive(Debug, Deserialize)]
struct DohJsonAnswer {
    #[serde(rename = "type")]
    rr_type: u16,
    data: String,
}

/// Parses RFC 8484 / DoH JSON (`application/dns-json`) answer records into IP addresses.
pub fn parse_doh_json_ips(body: &str) -> Vec<IpAddr> {
    let Ok(parsed) = serde_json::from_str::<DohJsonResponse>(body) else {
        return Vec::new();
    };
    let Some(answers) = parsed.answer else {
        return Vec::new();
    };
    answers
        .into_iter()
        .filter(|a| a.rr_type == 1 || a.rr_type == 28)
        .filter_map(|a| a.data.trim().parse::<IpAddr>().ok())
        .collect()
}

/// Filters out poisoned/bogon IPs (e.g. ISP blocks returning `0.0.0.0`, `127.0.0.1`, or `10.x.x.x`)
/// unless the hostname is literally `localhost` or an explicit IP address.
pub fn is_valid_public_or_expected_ip(host: &str, ip: IpAddr) -> bool {
    let trimmed = host.trim();
    if trimmed.eq_ignore_ascii_case("localhost") || trimmed.parse::<IpAddr>().is_ok() {
        return !ip.is_unspecified();
    }
    match ip {
        IpAddr::V4(v4) => {
            let oct = v4.octets();
            let is_cgnat = oct[0] == 100 && (oct[1] & 0b1100_0000) == 64;
            let is_doc = (oct[0] == 192 && oct[1] == 0 && oct[2] == 2)
                || (oct[0] == 198 && oct[1] == 51 && oct[2] == 100)
                || (oct[0] == 203 && oct[1] == 0 && oct[2] == 113);
            !(v4.is_unspecified()
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
                || is_cgnat
                || is_doc)
        }
        IpAddr::V6(v6) => {
            let seg = v6.segments();
            let is_ula = (seg[0] & 0xfe00) == 0xfc00;
            let is_link_local = (seg[0] & 0xffc0) == 0xfe80;
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                || is_ula
                || is_link_local)
        }
    }
}

/// Builds a minimal RFC 1035 / RFC 8484 DNS wire-format query for `host` and `qtype` (`1` = A, `28` = AAAA).
pub fn build_dns_wire_query(host: &str, qtype: u16) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    // Transaction ID=0x1337, RD=1 (0x0100), QDCOUNT=1
    pkt.extend_from_slice(&[0x13, 0x37, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in host.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            continue;
        }
        pkt.push(bytes.len() as u8);
        pkt.extend_from_slice(bytes);
    }
    pkt.push(0);
    pkt.extend_from_slice(&qtype.to_be_bytes());
    pkt.extend_from_slice(&1u16.to_be_bytes()); // QCLASS IN
    pkt
}

fn skip_dns_name(pkt: &[u8], mut pos: usize) -> Option<usize> {
    let mut steps = 0;
    while pos < pkt.len() && steps < 64 {
        let len = pkt[pos];
        if len == 0 {
            return Some(pos + 1);
        }
        if (len & 0xC0) == 0xC0 {
            return if pos + 1 < pkt.len() {
                Some(pos + 2)
            } else {
                None
            };
        }
        pos = pos.checked_add(1 + len as usize)?;
        steps += 1;
    }
    None
}

/// Parses A (`type=1`) and AAAA (`type=28`) IP addresses from an RFC 1035 DNS wire response.
pub fn parse_dns_wire_ips(pkt: &[u8]) -> Vec<IpAddr> {
    if pkt.len() < 12 {
        return Vec::new();
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;
    let mut pos = 12usize;
    for _ in 0..qdcount {
        let Some(next) = skip_dns_name(pkt, pos) else {
            return Vec::new();
        };
        if next + 4 > pkt.len() {
            return Vec::new();
        }
        pos = next + 4;
    }
    let mut ips = Vec::new();
    for _ in 0..ancount {
        let Some(next) = skip_dns_name(pkt, pos) else {
            break;
        };
        if next + 10 > pkt.len() {
            break;
        }
        let rtype = u16::from_be_bytes([pkt[next], pkt[next + 1]]);
        let rdlen = u16::from_be_bytes([pkt[next + 8], pkt[next + 9]]) as usize;
        let rdata_start = next + 10;
        let rdata_end = rdata_start.saturating_add(rdlen);
        if rdata_end > pkt.len() {
            break;
        }
        if rtype == 1 && rdlen == 4 {
            let v4 = Ipv4Addr::new(
                pkt[rdata_start],
                pkt[rdata_start + 1],
                pkt[rdata_start + 2],
                pkt[rdata_start + 3],
            );
            ips.push(IpAddr::V4(v4));
        } else if rtype == 28 && rdlen == 16 {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(&pkt[rdata_start..rdata_end]);
            ips.push(IpAddr::V6(Ipv6Addr::from(octets)));
        }
        pos = rdata_end;
    }
    ips
}

/// Resolves `host` directly against IP-literal DoH endpoints (`1.1.1.1`, `8.8.8.8`, `9.9.9.9`)
/// concurrently via RFC 8484 DNS-over-HTTPS wire protocol, filtering out poisoned/bogon IPs.
pub async fn resolve_doh_only(
    doh_client: &reqwest::Client,
    host: &str,
) -> Result<(Vec<IpAddr>, String), NetError> {
    let trimmed = host.trim();
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok((vec![ip], "IP Literal".to_string()));
    }
    if trimmed.eq_ignore_ascii_case("localhost") {
        return Ok((
            vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
            "Localhost".to_string(),
        ));
    }

    let wire_a = build_dns_wire_query(trimmed, 1);
    let mut set = tokio::task::JoinSet::new();
    for &endpoint in IP_LITERAL_DOH_ENDPOINTS {
        let client = doh_client.clone();
        let query_body = wire_a.clone();
        let host_owned = trimmed.to_string();
        let ep = endpoint.to_string();
        set.spawn(async move {
            if let Ok(resp) = client
                .post(&ep)
                .header("Content-Type", "application/dns-message")
                .header("Accept", "application/dns-message")
                .body(query_body)
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        let ips: Vec<IpAddr> = parse_dns_wire_ips(&bytes)
                            .into_iter()
                            .filter(|ip| is_valid_public_or_expected_ip(&host_owned, *ip))
                            .collect();
                        if !ips.is_empty() {
                            return Some((ips, ep));
                        }
                    }
                }
            }
            // Fallback JSON query on 1.1.1.1/dns-query or dns.google if POST wire is blocked
            if let Ok(resp) = client
                .get(&ep)
                .header("Accept", "application/dns-json")
                .query(&[("name", host_owned.as_str()), ("type", "A")])
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(body) = resp.text().await {
                        let ips: Vec<IpAddr> = parse_doh_json_ips(&body)
                            .into_iter()
                            .filter(|ip| is_valid_public_or_expected_ip(&host_owned, *ip))
                            .collect();
                        if !ips.is_empty() {
                            return Some((ips, ep));
                        }
                    }
                }
            }
            None
        });
    }

    while let Some(res) = set.join_next().await {
        if let Ok(Some((mut ips, ep))) = res {
            // Sort IPv4 addresses ahead of IPv6 so Windows hosts without IPv6 route don't stall
            ips.sort_by_key(|ip| match ip {
                IpAddr::V4(_) => 0,
                IpAddr::V6(_) => 1,
            });
            set.abort_all();
            return Ok((ips, ep));
        }
    }

    Err(NetError::Dns(format!(
        "All IP-literal DoH resolvers failed for '{host}'"
    )))
}

/// Hickory DNS resolver with anti-leak protection for SOCKS5/proxy connections
/// and IP-literal DoH fallback strictly scoped to Direct tabs.
pub struct DnsGuardResolver {
    resolver: TokioResolver,
    doh_client: reqwest::Client,
}

impl DnsGuardResolver {
    /// Initialize with system configuration and short-timeout reqwest client for Direct IP-literal DoH.
    pub fn new() -> Result<Self, NetError> {
        let builder = TokioResolver::builder_tokio()
            .map_err(|e| NetError::Dns(format!("Failed to initialize Hickory DNS builder: {e}")))?;
        let resolver = builder.build()
            .map_err(|e| NetError::Dns(format!("Failed to build Hickory DNS resolver: {e}")))?;
        let doh_client = reqwest::Client::builder()
            .timeout(Duration::from_millis(1200))
            .build()
            .map_err(|e| NetError::Dns(format!("Failed to build DoH client: {e}")))?;
        Ok(Self {
            resolver,
            doh_client,
        })
    }

    /// Resolve host to IP addresses with anti-leak enforcement.
    /// If `proxy_active` and `prevent_leaks` are both true, local DNS lookup is rejected to
    /// ensure queries are exclusively transmitted through the remote proxy tunnel.
    pub async fn resolve_host(&self, host: &str, proxy_active: bool, prevent_leaks: bool) -> Result<Vec<IpAddr>, NetError> {
        if proxy_active && prevent_leaks {
            return Err(NetError::DnsLeakPrevented(format!(
                "Local DNS query for '{host}' blocked by SOCKS5 anti-leak guard; must resolve remotely"
            )));
        }

        let response = self.resolver.lookup_ip(host).await
            .map_err(|e| NetError::Dns(format!("DNS resolution failed for '{host}': {e}")))?;

        let ips: Vec<IpAddr> = response.iter().collect();
        if ips.is_empty() {
            Err(NetError::Dns(format!("No IP records found for host '{host}'")))
        } else {
            Ok(ips)
        }
    }

    /// Resolve host for **direct tabs only** with IP-literal DoH fallback (`1.1.1.1`, `8.8.8.8`, `9.9.9.9`).
    ///
    /// **CRITICAL SECURITY INVARIANT:** If `proxy_active` is true, BOTH local Hickory DNS and
    /// direct IP-literal DoH are unconditionally refused (`NetError::DnsLeakPrevented`).
    pub async fn resolve_direct_with_doh_fallback(
        &self,
        host: &str,
        proxy_active: bool,
        _prevent_leaks: bool,
        allow_doh_fallback: bool,
    ) -> Result<DnsResolutionResult, NetError> {
        if proxy_active {
            return Err(NetError::DnsLeakPrevented(format!(
                "Direct/DoH fallback blocked for proxied tab host '{host}'; fail-closed rule requires remote proxy DNS"
            )));
        }

        if let Ok(ip) = host.trim().parse::<IpAddr>() {
            return Ok(DnsResolutionResult {
                ips: vec![ip],
                source: DnsResolutionSource::DirectLiteral,
            });
        }

        // Try DoH FIRST when permitted so ISP-poisoned system DNS cannot hijack blocked domains.
        if allow_doh_fallback {
            if let Ok((ips, endpoint)) = resolve_doh_only(&self.doh_client, host).await {
                return Ok(DnsResolutionResult {
                    ips,
                    source: DnsResolutionSource::DohIpLiteral { endpoint },
                });
            }
        }

        if let Ok(resp) = self.resolver.lookup_ip(host).await {
            let ips: Vec<IpAddr> = resp
                .iter()
                .filter(|ip| is_valid_public_or_expected_ip(host, *ip))
                .collect();
            if !ips.is_empty() {
                return Ok(DnsResolutionResult {
                    ips,
                    source: DnsResolutionSource::HickorySystem,
                });
            }
        }

        Err(NetError::Dns(format!(
            "Direct DNS and IP-literal DoH fallback exhausted for '{host}'"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_dns_leak_guard_blocks_when_proxy_active() {
        let resolver = DnsGuardResolver::new().unwrap();
        let res = resolver.resolve_host("example.com", true, true).await;
        assert!(matches!(res, Err(NetError::DnsLeakPrevented(_))));

        // Direct DoH fallback MUST NEVER trigger when proxy_active is true
        let doh_res = resolver
            .resolve_direct_with_doh_fallback("example.com", true, true, true)
            .await;
        assert!(matches!(doh_res, Err(NetError::DnsLeakPrevented(_))));
    }

    #[tokio::test]
    async fn test_direct_resolution() {
        let resolver = DnsGuardResolver::new().unwrap();
        let res = resolver.resolve_host("127.0.0.1", false, false).await;
        assert!(res.is_ok());

        let direct = resolver
            .resolve_direct_with_doh_fallback("127.0.0.1", false, true, true)
            .await
            .unwrap();
        assert_eq!(direct.source, DnsResolutionSource::DirectLiteral);
    }

    #[test]
    fn test_parse_doh_json_records() {
        let sample = r#"{"Status":0,"Answer":[{"name":"example.com","type":1,"TTL":300,"data":"93.184.216.34"}]}"#;
        let ips = parse_doh_json_ips(sample);
        assert_eq!(ips, vec!["93.184.216.34".parse::<IpAddr>().unwrap()]);
    }
}
