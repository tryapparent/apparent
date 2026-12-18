pub(super) const CURL_HTTP_STATUS: &str = concat!(
    "%{stderr}\nAPPARENT_RATE_REMAINING:%header{x-ratelimit-remaining}\nAPPARENT_RATE_LIMIT:%header{x-ratelimit-limit}\n",
    "APPARENT_RATE_RESET:%header{x-ratelimit-reset}\nAPPARENT_RETRY_AFTER:%header{retry-after}\n",
    "APPARENT_TRANSFER_SECONDS:%{time_total}\nAPPARENT_FIRST_BYTE_SECONDS:%{time_starttransfer}\n",
    "APPARENT_DNS_SECONDS:%{time_namelookup}\nAPPARENT_TCP_SECONDS:%{time_connect}\nAPPARENT_TLS_SECONDS:%{time_appconnect}\n",
    "APPARENT_REDIRECT_COUNT:%{num_redirects}\n",
    "APPARENT_DOWNLOADED_BYTES:%{size_download}\nAPPARENT_EXPECTED_BYTES:%header{content-length}\nAPPARENT_HTTP_STATUS:%{http_code}\n",
);

pub(super) fn get(url: &str, download: Option<(&Path, u64, &dyn Fn(UpdateProgress))>) -> Result<Vec<u8>> {
    let mut cmd = update_curl_command(url)?;
    if let Some((path, total_bytes, progress)) = download {
        cmd.args(["--fail", "--max-time", "1800", "--speed-limit", "1024", "--speed-time", "45", "--max-filesize", "1073741824"])
            .arg("--output").arg(path);
        download_output(receive_download(cmd, path, total_bytes, progress)?)
    } else {
        get_metadata(cmd, false)
    }
}

pub(super) fn get_release_page(url: &str) -> Result<Vec<u8>> {
    get_metadata(update_curl_command(url)?, true)
}

pub(super) fn with_release_quota<T>(discover: impl FnOnce() -> Result<T>) -> Result<T> {
    static RETRY_AT: Mutex<Option<Instant>> = Mutex::new(None);
    let mut retry_at = RETRY_AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    check_release_quota(&mut retry_at, Instant::now, discover)
}

fn update_curl_command(url: &str) -> Result<Command> {
    if !url.starts_with("https://") {
        return Err(updates::failure(Stage::Validation, anyhow::anyhow!("update URL must use HTTPS")));
    }
    let mut cmd = Command::new("curl");
    cmd.args(["--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10", "--user-agent", "Apparent", "--url", url]);
    cmd.args(["--write-out", CURL_HTTP_STATUS]);
    Ok(cmd)
}

fn get_metadata(mut command: Command, retry_gateway_timeout: bool) -> Result<Vec<u8>> {
    command.args(["--fail-with-body", "--max-time", "15", "--max-filesize", "4194304"]);
    let output = command.output().context("curl is required for updates")?;
    if retry_gateway_timeout && output.status.code() == Some(22) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let has_retry_after = curl_fact(&stderr, "APPARENT_RETRY_AFTER:")
            .is_some_and(|value| !value.trim().is_empty());
        if curl_http_status(&stderr) == Some(504) && !has_retry_after
            && curl_fact(&stderr, "APPARENT_RATE_REMAINING:") != Some("0")
        {
            let retry = command.args(["--max-time", "5"]).output().context("curl is required for updates")?;
            return download_output(retry);
        }
    }
    download_output(output)
}

fn check_release_quota<T>(
    retry_at: &mut Option<Instant>,
    now: impl Fn() -> Instant,
    fetch: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if retry_at.is_some_and(|deadline| now() < deadline) {
        return Err(updates::ReleaseQuotaCooldown.into());
    }
    let result = fetch();
    *retry_at = result.as_ref().err().and_then(updates::rate_limit_delay)
        .and_then(|delay| now().checked_add(delay));
    result
}

#[derive(Debug)]
pub(super) struct PublicReleaseLimit;

impl std::fmt::Display for PublicReleaseLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GitHub limits public release discovery to 1000 results")
    }
}

impl std::error::Error for PublicReleaseLimit {}

fn curl_http_status(stderr: &str) -> Option<u16> {
    stderr.lines().last().and_then(|line| line.strip_prefix("APPARENT_HTTP_STATUS:"))
        .filter(|value| value.len() == 3 && value.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|value| value.parse().ok())
}

fn curl_fact<'a>(stderr: &'a str, prefix: &str) -> Option<&'a str> {
    stderr.lines().rev().find_map(|line| line.strip_prefix(prefix))
}

pub(super) fn download_output(result: std::process::Output) -> Result<Vec<u8>> {
    if !result.status.success() {
        let stderr = String::from_utf8_lossy(&result.stderr);
        let http_status = curl_http_status(&stderr);
        let public_release_limit = http_status == Some(422) && result.stdout.len() <= 4096
            && serde_json::from_slice::<serde_json::Value>(&result.stdout).is_ok_and(|body| {
                body["message"] == "Only the first 1000 results are available."
            });
        let numeric = |prefix: &str| curl_fact(&stderr, prefix)
            .filter(|value| !value.is_empty() && value.len() <= 10 && value.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|value| value.parse::<u32>().ok());
        let milliseconds = |prefix, minimum| stderr.lines().rev().find_map(|line| line.strip_prefix(prefix))
            .and_then(|raw| raw.parse::<f64>().ok())
            .filter(|seconds| (minimum..=600.0).contains(seconds))
            .map(|seconds| (seconds * 1000.0).round() as u32);
        let responded = http_status.is_some_and(|code| (100..=599).contains(&code));
        let before_response = result.status.code() == Some(28) && !responded;
        let connect_failed = result.status.code() == Some(7);
        let milestone = |prefix| before_response.then(|| milliseconds(prefix, 0.000_001)).flatten();
        let http = updates::Http {
            status: http_status,
            transfer_ms: milliseconds("APPARENT_TRANSFER_SECONDS:", 0.0),
            first_byte_ms: milliseconds("APPARENT_FIRST_BYTE_SECONDS:", 0.0).filter(|_| responded),
            dns_ms: milestone("APPARENT_DNS_SECONDS:"),
            tcp_ms: milestone("APPARENT_TCP_SECONDS:"),
            tls_ms: milestone("APPARENT_TLS_SECONDS:"),
            redirect_count: connect_failed.then(|| numeric("APPARENT_REDIRECT_COUNT:").filter(|count| *count <= 50)).flatten(),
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
