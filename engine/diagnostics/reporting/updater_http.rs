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
    pub downloaded_bytes: Option<u32>,
    pub expected_bytes: Option<u32>,
    #[serde(rename = "http_status")]
    pub status: Option<u16>,
    pub rate_limit_remaining: Option<u32>,
    pub rate_limit_limit: Option<u32>,
    pub rate_limit_reset_after_seconds: Option<u32>,
    pub retry_after_seconds: Option<u32>,
}
