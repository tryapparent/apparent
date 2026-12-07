pub(super) const CURL_HTTP_STATUS: &str = concat!(
    "%{stderr}\nAPPARENT_RATE_REMAINING:%header{x-ratelimit-remaining}\nAPPARENT_RATE_LIMIT:%header{x-ratelimit-limit}\n",
    "APPARENT_RATE_RESET:%header{x-ratelimit-reset}\nAPPARENT_RETRY_AFTER:%header{retry-after}\n",
    "APPARENT_TRANSFER_SECONDS:%{time_total}\nAPPARENT_FIRST_BYTE_SECONDS:%{time_starttransfer}\n",
    "APPARENT_DNS_SECONDS:%{time_namelookup}\nAPPARENT_TCP_SECONDS:%{time_connect}\nAPPARENT_TLS_SECONDS:%{time_appconnect}\n",
    "APPARENT_DOWNLOADED_BYTES:%{size_download}\nAPPARENT_EXPECTED_BYTES:%header{content-length}\nAPPARENT_HTTP_STATUS:%{http_code}\n",
);

#[derive(Debug)]
pub(super) struct PublicReleaseLimit;

impl std::fmt::Display for PublicReleaseLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GitHub limits public release discovery to 1000 results")
    }
}

impl std::error::Error for PublicReleaseLimit {}

pub(super) fn download_output(result: std::process::Output) -> Result<Vec<u8>> {
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        let http_status = stderr.lines().last().and_then(|line| line.strip_prefix("APPARENT_HTTP_STATUS:"))
            .filter(|value| value.len() == 3 && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u16>().ok());
        let public_release_limit = http_status == Some(422) && result.stdout.len() <= 4096
            && serde_json::from_slice::<serde_json::Value>(&result.stdout).is_ok_and(|body| {
                body["message"] == "Only the first 1000 results are available."
            });
        let numeric = |prefix: &str| stderr.lines().rev().find_map(|line| line.strip_prefix(prefix))
            .filter(|value| !value.is_empty() && value.len() <= 10 && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u32>().ok());
        let milliseconds = |prefix, minimum| stderr.lines().rev().find_map(|line| line.strip_prefix(prefix))
            .and_then(|raw| raw.parse::<f64>().ok())
            .filter(|seconds| (minimum..=600.0).contains(seconds))
            .map(|seconds| (seconds * 1000.0).round() as u32);
        let responded = http_status.is_some_and(|code| (100..=599).contains(&code));
        let before_response = result.status.code() == Some(28) && !responded;
        let milestone = |prefix| before_response.then(|| milliseconds(prefix, 0.000_001)).flatten();
        let http = updates::Http {
            status: http_status,
            transfer_ms: milliseconds("APPARENT_TRANSFER_SECONDS:", 0.0),
            first_byte_ms: milliseconds("APPARENT_FIRST_BYTE_SECONDS:", 0.0).filter(|_| responded),
            dns_ms: milestone("APPARENT_DNS_SECONDS:"),
            tcp_ms: milestone("APPARENT_TCP_SECONDS:"),
            tls_ms: milestone("APPARENT_TLS_SECONDS:"),
            downloaded_bytes: numeric("APPARENT_DOWNLOADED_BYTES:").filter(|bytes| *bytes <= 1_073_741_824),
            expected_bytes: numeric("APPARENT_EXPECTED_BYTES:").filter(|bytes| *bytes <= 1_073_741_824),
            rate_limit_remaining: numeric("APPARENT_RATE_REMAINING:"),
            rate_limit_limit: numeric("APPARENT_RATE_LIMIT:"),
            rate_limit_reset_after_seconds: numeric("APPARENT_RATE_RESET:").and_then(|reset| {
                reset_after_seconds(reset, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
            }),
            retry_after_seconds: numeric("APPARENT_RETRY_AFTER:")};
        let cause = public_release_limit.then(|| anyhow::Error::new(PublicReleaseLimit))
            .unwrap_or_else(|| anyhow::anyhow!("download failed: {stderr}"));
        return Err(updates::command_failure(updates::Process::Curl, result.status, http, cause));
    }
    Ok(result.stdout)
}

pub(super) fn reset_after_seconds(reset: u32, now: u64) -> Option<u32> {
    u64::from(reset).checked_sub(now).filter(|seconds| *seconds <= 86_400).map(|seconds| seconds as u32)
}
