use std::time::{Duration, Instant};

use anyhow::Context;
use redis::AsyncCommands;

use crate::MacroCache;

pub static MACRO_MOBILE_LOGIN_SESSION_PREFIX: &str = "mbl_login:";
pub static MACRO_MOBILE_LOGIN_SESSION_EXPIRY_SECONDS: u64 = 5 * 60;

/// This is the length of time a passwordless login code is valid for within FusionAuth
/// This matches the time configured in the fusionauth tenant with some buffer time (30s)
pub static MACRO_PASSWORDLESS_LOGIN_CODE_EXPIRY_SECONDS: u64 = 630;

/// How long after account creation the first completed login is still
/// attributed as a signup (the create-user webhook and the auth callback run
/// within the same auth flow, so this only needs to cover slow IdP round trips).
pub static MACRO_JUST_SIGNED_UP_EXPIRY_SECONDS: u64 = 30 * 60;

/// How long Meta click ids captured at SSO start wait for the create-user
/// webhook. The IdP round trip is the same window as the signup marker.
pub static MACRO_SIGNUP_META_EXPIRY_SECONDS: u64 = MACRO_JUST_SIGNED_UP_EXPIRY_SECONDS;

/// Reads a mobile login session and deletes it in one step, returning the
/// stored refresh token and its remaining lifetime in milliseconds.
const TAKE_MOBILE_LOGIN_SESSION: &str = r"
local refresh_token = redis.call('GET', KEYS[1])
if not refresh_token then
  return false
end
local remaining_ms = redis.call('PTTL', KEYS[1])
redis.call('DEL', KEYS[1])
return {refresh_token, remaining_ms}
";

/// Wrong guesses a passwordless login code takes before it is deleted.
pub static MACRO_PASSWORDLESS_LOGIN_CODE_MAX_WRONG_GUESSES: u64 = 5;

/// Compares a guess with the stored code. A wrong guess counts against the
/// code (the count lives no longer than a code does) and the last allowed one
/// deletes the code. Returns 0 when there is no code, 1 on a match, 2 when
/// wrong.
const CHECK_PASSWORDLESS_LOGIN_CODE: &str = r"
local stored = redis.call('GET', KEYS[1])
if not stored then
  return 0
end
if stored == ARGV[1] then
  return 1
end
local wrong = redis.call('INCR', KEYS[2])
if redis.call('TTL', KEYS[2]) < 0 then
  redis.call('EXPIRE', KEYS[2], ARGV[3])
end
if wrong >= tonumber(ARGV[2]) then
  redis.call('DEL', KEYS[1])
end
return 2
";

/// What checking a guess against a stored passwordless login code found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordlessCodeCheck {
    /// The email has no live code: never sent, expired, or guessed too often.
    NoCode,
    /// The guess is the code.
    Matches,
    /// The guess is not the code; it counts against it.
    Wrong,
}

fn passwordless_login_code_failures_key(email: &str) -> String {
    format!("pw_login_code_wrong:{email}")
}

fn mobile_login_session_key(session_code: &str) -> String {
    format!("{MACRO_MOBILE_LOGIN_SESSION_PREFIX}{session_code}")
}

/// A redeemed session code's session: the refresh token it was minted for and
/// the moment the code expires. `Debug` leaves the token out.
pub struct MobileLoginSession {
    refresh_token: String,
    expires_at: Instant,
}

impl MobileLoginSession {
    /// The refresh token the session code was minted for.
    pub fn refresh_token(&self) -> &str {
        &self.refresh_token
    }

    /// How long the code has left, counted from its original deadline.
    fn remaining(&self) -> Duration {
        self.expires_at.saturating_duration_since(Instant::now())
    }
}

impl std::fmt::Debug for MobileLoginSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MobileLoginSession")
            .field("remaining", &self.remaining())
            .finish_non_exhaustive()
    }
}

/// Generates the rate limit key for channel invites for a given ip
macro_rules! macro_passwordless_login_code {
    ($email:expr) => {
        format!("pw_login_code:{}", $email)
    };
}

/// Generates the "account was just created" marker key for a given email
macro_rules! macro_just_signed_up {
    ($email:expr) => {
        format!("just_signed_up:{}", $email)
    };
}

impl MacroCache {
    /// **LEGACY** removes a user's session from redis
    /// This is used for legacy auth only
    pub async fn delete_user(&self, user_id: &str) -> anyhow::Result<()> {
        let mut keys: Vec<String> = vec![user_id.to_string()];

        let session_id = macro_redis::get::get_optional::<String>(&self.inner, user_id).await?;

        if let Some(session_id) = session_id {
            keys.push(session_id.clone());
            keys.push(format!("{session_id}-id"));
        }

        let keys = keys.iter().map(|k| k.as_str()).collect::<Vec<&str>>();
        macro_redis::delete::delete_multiple(&self.inner, &keys).await
    }

    /// Stores a mobile login session under a freshly minted session code.
    ///
    /// Errors never name the key: it embeds the code, and callers log them.
    pub async fn set_mobile_login_session(
        &self,
        session_code: &str,
        refresh_token: &str,
    ) -> anyhow::Result<()> {
        let mut connection = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("unable to connect to redis")?;
        connection
            .set_ex::<_, _, ()>(
                mobile_login_session_key(session_code),
                refresh_token,
                MACRO_MOBILE_LOGIN_SESSION_EXPIRY_SECONDS,
            )
            .await
            .context("unable to store mobile login session")
    }

    /// Redeems a session code: returns its session and deletes it in one
    /// atomic step, so a code succeeds at most once however many callers race
    /// for it. `None` means the code is unknown, expired or already redeemed.
    pub async fn take_mobile_login_session(
        &self,
        session_code: &str,
    ) -> anyhow::Result<Option<MobileLoginSession>> {
        let mut connection = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("unable to connect to redis")?;
        let taken: Option<(String, i64)> = redis::Script::new(TAKE_MOBILE_LOGIN_SESSION)
            .key(mobile_login_session_key(session_code))
            .invoke_async(&mut connection)
            .await
            .context("unable to redeem mobile login session")?;
        // Fix the deadline now: a restore after a slow refresh must not get
        // back the time the refresh took.
        Ok(
            taken.map(|(refresh_token, remaining_ms)| MobileLoginSession {
                refresh_token,
                expires_at: Instant::now()
                    + Duration::from_millis(u64::try_from(remaining_ms).unwrap_or(0)),
            }),
        )
    }

    /// Puts back a session whose redemption failed after it was taken, until
    /// its original deadline, so the client can retry. Never restores an
    /// expired code or overwrites one that exists again. Returns whether it
    /// was restored.
    pub async fn restore_mobile_login_session(
        &self,
        session_code: &str,
        session: &MobileLoginSession,
    ) -> anyhow::Result<bool> {
        let remaining_ms = u64::try_from(session.remaining().as_millis()).unwrap_or(u64::MAX);
        if remaining_ms == 0 {
            return Ok(false);
        }
        let mut connection = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("unable to connect to redis")?;
        let options = redis::SetOptions::default()
            .conditional_set(redis::ExistenceCheck::NX)
            .with_expiration(redis::SetExpiry::PX(remaining_ms));
        let restored: Option<String> = connection
            .set_options(
                mobile_login_session_key(session_code),
                &session.refresh_token,
                options,
            )
            .await
            .context("unable to restore mobile login session")?;
        Ok(restored.is_some())
    }

    /// Sets the passwordless login code for a given email. A new code starts
    /// with no wrong guesses against it.
    pub async fn set_passwordless_login_code(&self, email: &str, code: &str) -> anyhow::Result<()> {
        let email = email.to_lowercase();
        let mut connection = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("unable to connect to redis")?;
        redis::pipe()
            .atomic()
            .set_ex(
                macro_passwordless_login_code!(email),
                code,
                MACRO_PASSWORDLESS_LOGIN_CODE_EXPIRY_SECONDS,
            )
            .del(passwordless_login_code_failures_key(&email))
            .exec_async(&mut connection)
            .await
            .context("unable to set passwordless login code")
    }

    /// Checks a guess against the email's stored passwordless login code. A
    /// wrong guess counts against the code, and the
    /// [`MACRO_PASSWORDLESS_LOGIN_CODE_MAX_WRONG_GUESSES`]th deletes it, so
    /// no code takes more guesses than that however they are spread out.
    pub async fn check_passwordless_login_code(
        &self,
        email: &str,
        guess: &str,
    ) -> anyhow::Result<PasswordlessCodeCheck> {
        let email = email.to_lowercase();
        let mut connection = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("unable to connect to redis")?;
        let outcome: i64 = redis::Script::new(CHECK_PASSWORDLESS_LOGIN_CODE)
            .key(macro_passwordless_login_code!(email))
            .key(passwordless_login_code_failures_key(&email))
            .arg(guess)
            .arg(MACRO_PASSWORDLESS_LOGIN_CODE_MAX_WRONG_GUESSES)
            .arg(MACRO_PASSWORDLESS_LOGIN_CODE_EXPIRY_SECONDS)
            .invoke_async(&mut connection)
            .await
            .context("unable to check passwordless login code")?;
        match outcome {
            0 => Ok(PasswordlessCodeCheck::NoCode),
            1 => Ok(PasswordlessCodeCheck::Matches),
            2 => Ok(PasswordlessCodeCheck::Wrong),
            other => anyhow::bail!("unexpected passwordless code check outcome {other}"),
        }
    }

    /// Marks an account as just created so the auth callback that completes the
    /// same flow can attribute the login as a signup.
    pub async fn mark_user_just_signed_up(&self, email: &str) -> anyhow::Result<()> {
        let key = macro_just_signed_up!(email.to_lowercase());
        macro_redis::set::set_with_expiry(&self.inner, &key, 1, MACRO_JUST_SIGNED_UP_EXPIRY_SECONDS)
            .await
    }

    /// Consumes the just-signed-up marker for an email. Returns true exactly
    /// once per marker: GETDEL is atomic, so the first caller wins.
    pub async fn take_user_just_signed_up(&self, email: &str) -> anyhow::Result<bool> {
        let key = macro_just_signed_up!(email.to_lowercase());
        let value = macro_redis::get::get_del_optional::<u8>(&self.inner, &key).await?;
        Ok(value.is_some())
    }

    /// Stores Meta click ids for the browser that started SSO from `ip` with
    /// `user_agent`. A different browser at the same address keeps its own slot.
    pub async fn stash_signup_meta(
        &self,
        ip: &str,
        user_agent: &str,
        json: &str,
    ) -> anyhow::Result<()> {
        let key = signup_meta_key(ip, user_agent);
        macro_redis::set::set_with_expiry(&self.inner, &key, json, MACRO_SIGNUP_META_EXPIRY_SECONDS)
            .await
    }

    /// Takes the Meta click ids stashed for this address and user agent.
    pub async fn take_signup_meta(
        &self,
        ip: &str,
        user_agent: &str,
    ) -> anyhow::Result<Option<String>> {
        let key = signup_meta_key(ip, user_agent);
        macro_redis::get::get_del_optional::<String>(&self.inner, &key).await
    }
}

fn signup_meta_key(ip: &str, user_agent: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let mut hasher = DefaultHasher::new();
    user_agent.hash(&mut hasher);
    format!("signup_meta:{ip}:{:x}", hasher.finish())
}

#[cfg(test)]
mod test;
