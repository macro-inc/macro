/// The test deployments' TOTP secret for the operator API (RFC 6238's own).
pub const OPERATOR_TOTP_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

pub fn operator_totp() -> std::sync::Arc<connect_admin::domain::totp::Totp> {
    std::sync::Arc::new(
        connect_admin::domain::totp::Totp::from_base32(OPERATOR_TOTP_SECRET).unwrap(),
    )
}

/// The operator API's second factor right now.
pub fn operator_otp() -> String {
    operator_totp().code_at(connect_admin::domain::totp::now_secs())
}
