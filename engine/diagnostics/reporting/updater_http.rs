#[derive(Clone, Debug, Default, serde::Serialize)]
pub(crate) struct Http {
    pub transfer_ms: Option<u32>,
    pub first_byte_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dns_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tcp_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tls_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect_count: Option<u32>,
    pub downloaded_bytes: Option<u32>,
    pub expected_bytes: Option<u32>,
    #[serde(rename = "http_status")]
    pub status: Option<u16>,
    pub rate_limit_remaining: Option<u32>,
    pub rate_limit_limit: Option<u32>,
    pub rate_limit_reset_after_seconds: Option<u32>,
    pub retry_after_seconds: Option<u32>,
}

#[derive(Debug)]
pub(crate) struct ReleaseQuotaCooldown;
impl fmt::Display for ReleaseQuotaCooldown {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GitHub release discovery is waiting for its rate limit to reset")
    }
}
impl Error for ReleaseQuotaCooldown {}

pub(crate) fn is_release_quota_cooldown(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.is::<ReleaseQuotaCooldown>())
}

pub(crate) fn is_rate_limited(error: &anyhow::Error) -> bool {
    is_release_quota_cooldown(error) || rate_limit_delay(error).is_some()
}

pub(crate) fn rate_limit_delay(error: &anyhow::Error) -> Option<std::time::Duration> {
    let http = error.chain().filter_map(|cause| cause.downcast_ref::<CommandFailure>())
        .map(|failure| &failure.http)
        .find(|http| http.status == Some(429)
            || http.status == Some(403)
                && (http.rate_limit_remaining == Some(0) || http.retry_after_seconds.is_some()))?;
    let seconds = http.retry_after_seconds.into_iter()
        .chain(http.rate_limit_reset_after_seconds.filter(|_| http.rate_limit_remaining == Some(0)))
        .max().filter(|seconds| *seconds > 0).unwrap_or(60);
    Some(std::time::Duration::from_secs(u64::from(seconds)))
}
