use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::{ACCEPT, AUTHORIZATION};

use crate::error::{CarchError, Result};

const REPO: &str = "harilvfs/carch";

/// Raw Cargo.toml version, no `v` prefix.
#[must_use]
pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Version string with `v` prefix.
#[must_use]
pub fn get_current_version() -> String {
    format!("v{}", current_version())
}

fn github_token() -> Option<String> {
    ["GITHUB_TOKEN", "GH_TOKEN"].iter().find_map(|name| {
        std::env::var(name)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })
}

fn header_u64(headers: &reqwest::header::HeaderMap, name: &str) -> Option<u64> {
    headers.get(name).and_then(|value| value.to_str().ok()).and_then(|value| value.parse().ok())
}

fn rate_limit_wait(retry_after: Option<u64>, reset: Option<u64>) -> Option<Duration> {
    if let Some(seconds) = retry_after {
        return Some(Duration::from_secs(seconds));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    reset.and_then(|timestamp| timestamp.checked_sub(now)).map(Duration::from_secs)
}

fn rate_limit_message(wait: Option<Duration>, has_token: bool) -> String {
    let mut message = String::from("GitHub API rate limit reached");
    match wait {
        Some(wait) if wait.as_secs() > 0 => {
            let minutes = wait.as_secs().div_ceil(60);
            if minutes == 1 {
                message.push_str("; try again in about 1 minute");
            } else {
                message.push_str(&format!("; try again in about {minutes} minutes"));
            }
        }
        _ => message.push_str("; try again later"),
    }
    if !has_token {
        message.push_str(" (set GITHUB_TOKEN or GH_TOKEN to raise the limit)");
    }
    message
}

fn api_error_message(body: &[u8]) -> Option<String> {
    let data: serde_json::Value = serde_json::from_slice(body).ok()?;
    data.get("message").and_then(|value| value.as_str()).map(str::to_string)
}

/// Latest release tag, including the `v` prefix.
pub fn latest_tag() -> Result<String> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let client = reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("carch/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| CarchError::Update(format!("failed to create HTTP client: {error}")))?;

    let mut request = client
        .get(&url)
        .header(ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    let token = github_token();
    if let Some(token) = &token {
        request = request.header(AUTHORIZATION, format!("Bearer {token}"));
    }

    let response = request
        .send()
        .map_err(|error| CarchError::Update(format!("failed to reach {url}: {error}")))?;
    let status = response.status().as_u16();
    let remaining = header_u64(response.headers(), "x-ratelimit-remaining");
    let reset = header_u64(response.headers(), "x-ratelimit-reset");
    let retry_after = header_u64(response.headers(), "retry-after");
    let body = response
        .bytes()
        .map_err(|error| CarchError::Update(format!("failed to read {url}: {error}")))?;

    if status == 200 {
        let data: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|error| CarchError::Update(format!("failed to parse {url}: {error}")))?;
        let tag = data
            .get("tag_name")
            .and_then(|value| value.as_str())
            .filter(|tag| tag.starts_with('v'))
            .ok_or_else(|| {
                CarchError::Update("latest release did not include a version tag".into())
            })?;
        return Ok(tag.to_string());
    }
    if status == 404 {
        return Err(CarchError::Update("no published carch release was found".into()));
    }
    if status == 429 || (status == 403 && (remaining == Some(0) || retry_after.is_some())) {
        return Err(CarchError::Update(rate_limit_message(
            rate_limit_wait(retry_after, reset),
            token.is_some(),
        )));
    }
    if let Some(message) = api_error_message(&body) {
        return Err(CarchError::Update(format!("GitHub API returned HTTP {status}: {message}")));
    }
    Err(CarchError::Update(format!("GitHub API returned HTTP {status} for {url}")))
}

pub fn get_latest_version() -> Result<String> {
    Ok(latest_tag()?.trim_start_matches('v').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_version_is_nonempty() {
        assert!(!current_version().is_empty());
    }

    #[test]
    fn current_version_is_valid_semver_shape() {
        let v = current_version();
        let first = v.split('.').next().unwrap_or("");
        assert!(first.chars().all(|c| c.is_ascii_digit()), "expected digit prefix, got {v:?}");
    }

    #[test]
    fn get_current_version_has_v_prefix() {
        let v = get_current_version();
        assert!(v.starts_with('v'), "expected 'v' prefix, got {v:?}");
        assert_eq!(&v[1..], current_version());
    }

    #[test]
    fn explains_rate_limits() {
        let message = rate_limit_message(Some(Duration::from_secs(125)), false);
        assert!(message.contains("about 3 minutes"));
        assert!(message.contains("GITHUB_TOKEN"));
        assert!(!rate_limit_message(Some(Duration::from_secs(30)), true).contains("GITHUB_TOKEN"));
    }
}
