use crate::MacroCache;

/// One key for the whole service: it counts new accounts asked for by email
/// code, whatever the address or client.
const EMAIL_CODE_SIGNUP_KEY: &str = "rtl_email_code_signup";

impl MacroCache {
    /// Counts one new account asked for by email code at `now_unix_seconds`
    /// and returns how many each trailing window of `windows_minutes` holds,
    /// this one included, in the order given.
    pub async fn count_email_code_signup(
        &self,
        now_unix_seconds: u64,
        windows_minutes: &[u32],
    ) -> anyhow::Result<Vec<u64>> {
        macro_redis::incr::incr_in_sliding_windows(
            &self.inner,
            EMAIL_CODE_SIGNUP_KEY,
            now_unix_seconds,
            windows_minutes,
        )
        .await
    }
}
