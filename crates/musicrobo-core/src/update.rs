use crate::logging::log_warn;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/mertcetn/Musicrobo/releases/latest";
pub const RELEASES_PAGE_URL: &str =
    "https://github.com/mertcetn/Musicrobo/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub latest_tag: String,
    pub release_url: String,
    pub update_available: bool,
}

#[derive(Debug, Deserialize)]
struct GithubLatestRelease {
    tag_name: String,
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
}

/// Parses `v1.2.3`, `1.2.3-abc`, or `1.2` into `(major, minor, patch)`.
pub fn parse_semver_triple(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `true` when `latest` has a strictly higher `(major, minor, patch)` than `current`.
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_triple(current), parse_semver_triple(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn display_version_from_tag(tag: &str) -> String {
    match parse_semver_triple(tag) {
        Some((maj, min, pat)) => format!("{maj}.{min}.{pat}"),
        None => tag.trim().trim_start_matches(['v', 'V']).to_string(),
    }
}

/// Queries GitHub Releases for the latest published version of Musicrobo.
pub fn check_for_update() -> Result<UpdateInfo, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .tls_config(tls)
        .http_status_as_error(false)
        .build();
    let agent: ureq::Agent = config.into();
    let ua = format!("Musicrobo/{CURRENT_VERSION}");

    let mut resp = agent
        .get(RELEASES_API_URL)
        .header("User-Agent", &ua)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| {
            let msg = format!("Update check request failed: {e}");
            log_warn("update", &msg);
            msg
        })?;

    let status = resp.status().as_u16();
    if status != 200 {
        let msg = format!("Update check returned HTTP {status}");
        log_warn("update", &msg);
        return Err(msg);
    }

    let body = resp.body_mut().read_to_string().map_err(|e| {
        let msg = format!("Update check body read failed: {e}");
        log_warn("update", &msg);
        msg
    })?;
    let parsed: GithubLatestRelease = serde_json::from_str(&body).map_err(|e| {
        let msg = format!("Update check JSON parse failed: {e}");
        log_warn("update", &msg);
        msg
    })?;

    let update_available = !parsed.draft && is_newer_version(CURRENT_VERSION, &parsed.tag_name);
    let release_url = parsed
        .html_url
        .filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        .unwrap_or_else(|| RELEASES_PAGE_URL.to_string());

    Ok(UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: display_version_from_tag(&parsed.tag_name),
        latest_tag: parsed.tag_name,
        release_url,
        update_available,
    })
}

#[cfg(test)]
mod tests {
    use super::{is_newer_version, parse_semver_triple};

    #[test]
    fn parses_semver_triples_with_prefixes_and_suffixes() {
        assert_eq!(parse_semver_triple("0.1.0"), Some((0, 1, 0)));
        assert_eq!(parse_semver_triple("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_semver_triple("v0.1.0-6f2c7d7"), Some((0, 1, 0)));
        assert_eq!(parse_semver_triple("V2.4"), Some((2, 4, 0)));
        assert_eq!(parse_semver_triple("invalid"), None);
        assert_eq!(parse_semver_triple("1.2.3.4"), None);
    }

    #[test]
    fn detects_strictly_newer_versions_only() {
        assert!(!is_newer_version("0.1.0", "v0.1.0"));
        assert!(!is_newer_version("0.1.0", "v0.1.0-6f2c7d7"));
        assert!(!is_newer_version("1.0.0", "v0.9.9"));
        assert!(is_newer_version("0.1.0", "v0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "1.0.0"));
    }
}
