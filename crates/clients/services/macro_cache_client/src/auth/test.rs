//! Run against the CI Redis, or set `REDIS_URL` to a private one.
use super::*;

macro_env_var::maybe_env_var! {
    struct RedisUrl;
}

fn cache() -> MacroCache {
    let redis_url = RedisUrl::new();
    let url = redis_url
        .as_ref()
        .and_then(RedisUrl::value)
        .unwrap_or("redis://127.0.0.1:6379");
    MacroCache::new(url)
}

fn fresh_code(label: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("test-{label}-{nanos}")
}

#[tokio::test]
async fn a_session_code_redeems_once() {
    let cache = cache();
    let code = fresh_code("once");
    cache
        .set_mobile_login_session(&code, "fake-refresh-token")
        .await
        .unwrap();

    let first = cache.take_mobile_login_session(&code).await.unwrap();
    assert_eq!(
        first.as_ref().map(MobileLoginSession::refresh_token),
        Some("fake-refresh-token")
    );

    let second = cache.take_mobile_login_session(&code).await.unwrap();
    assert!(second.is_none(), "a redeemed code must not redeem again");
}

#[tokio::test]
async fn concurrent_redemptions_yield_exactly_one_success() {
    const CONTENDERS: usize = 32;
    let cache = cache();
    let code = fresh_code("race");
    cache
        .set_mobile_login_session(&code, "fake-refresh-token")
        .await
        .unwrap();

    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(CONTENDERS));
    let tasks: Vec<_> = (0..CONTENDERS)
        .map(|_| {
            let cache = cache.clone();
            let code = code.clone();
            let barrier = barrier.clone();
            tokio::spawn(async move {
                barrier.wait().await;
                cache.take_mobile_login_session(&code).await.unwrap()
            })
        })
        .collect();

    let mut successes = 0;
    for task in tasks {
        if task.await.unwrap().is_some() {
            successes += 1;
        }
    }
    assert_eq!(
        successes, 1,
        "exactly one concurrent redemption may succeed"
    );
}

#[tokio::test]
async fn a_restored_session_redeems_once_more_within_its_lifetime() {
    let cache = cache();
    let code = fresh_code("restore");
    cache
        .set_mobile_login_session(&code, "fake-refresh-token")
        .await
        .unwrap();

    let mut taken = cache
        .take_mobile_login_session(&code)
        .await
        .unwrap()
        .unwrap();
    let lifetime = std::time::Duration::from_secs(MACRO_MOBILE_LOGIN_SESSION_EXPIRY_SECONDS);
    assert!(!taken.remaining().is_zero() && taken.remaining() <= lifetime);
    // Most of the code's lifetime went by while the refresh failed.
    let left = std::time::Duration::from_secs(2);
    taken.expires_at = std::time::Instant::now() + left;
    assert!(
        cache
            .restore_mobile_login_session(&code, &taken)
            .await
            .unwrap()
    );

    let again = cache
        .take_mobile_login_session(&code)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.refresh_token(), "fake-refresh-token");
    // The restore keeps the original deadline instead of starting a new one.
    // Redis keeps whole milliseconds, so allow one.
    assert!(!again.remaining().is_zero());
    assert!(again.remaining() <= left + std::time::Duration::from_millis(1));
    assert!(
        cache
            .take_mobile_login_session(&code)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_restore_never_overwrites_a_live_code() {
    let cache = cache();
    let code = fresh_code("no-overwrite");
    cache
        .set_mobile_login_session(&code, "fake-first-token")
        .await
        .unwrap();
    let taken = cache
        .take_mobile_login_session(&code)
        .await
        .unwrap()
        .unwrap();
    cache
        .set_mobile_login_session(&code, "fake-second-token")
        .await
        .unwrap();

    assert!(
        !cache
            .restore_mobile_login_session(&code, &taken)
            .await
            .unwrap()
    );
    let live = cache
        .take_mobile_login_session(&code)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(live.refresh_token(), "fake-second-token");
}

#[tokio::test]
async fn errors_and_debug_output_never_contain_the_code_or_token() {
    let cache = MacroCache::new("redis://127.0.0.1:1");
    let code = fresh_code("unreachable");

    let set = cache
        .set_mobile_login_session(&code, "fake-refresh-token")
        .await
        .unwrap_err();
    let take = cache.take_mobile_login_session(&code).await.unwrap_err();
    for error in [set, take] {
        let text = format!("{error:?}");
        assert!(!text.contains(&code), "{text}");
        assert!(!text.contains("fake-refresh-token"), "{text}");
    }

    let session = MobileLoginSession {
        refresh_token: "fake-refresh-token".into(),
        expires_at: std::time::Instant::now(),
    };
    assert!(!format!("{session:?}").contains("fake-refresh-token"));
}

#[tokio::test]
async fn a_session_past_its_original_deadline_is_not_restored() {
    let cache = cache();
    let code = fresh_code("expired");
    cache
        .set_mobile_login_session(&code, "fake-refresh-token")
        .await
        .unwrap();
    let mut taken = cache
        .take_mobile_login_session(&code)
        .await
        .unwrap()
        .unwrap();
    // The refresh outlasted the code's original five minutes.
    taken.expires_at = std::time::Instant::now() - std::time::Duration::from_millis(1);

    assert!(
        !cache
            .restore_mobile_login_session(&code, &taken)
            .await
            .unwrap()
    );
    assert!(
        cache
            .take_mobile_login_session(&code)
            .await
            .unwrap()
            .is_none()
    );
}

fn fresh_email(label: &str) -> String {
    format!("{}@example.com", fresh_code(label))
}

#[tokio::test]
async fn the_right_code_matches() {
    let cache = cache();
    let email = fresh_email("match");
    cache
        .set_passwordless_login_code(&email, "123456")
        .await
        .unwrap();

    assert_eq!(
        cache
            .check_passwordless_login_code(&email, "123456")
            .await
            .unwrap(),
        PasswordlessCodeCheck::Matches
    );
}

#[tokio::test]
async fn an_email_without_a_code_has_nothing_to_match() {
    let cache = cache();
    assert_eq!(
        cache
            .check_passwordless_login_code(&fresh_email("none"), "123456")
            .await
            .unwrap(),
        PasswordlessCodeCheck::NoCode
    );
}

#[tokio::test]
async fn the_fifth_wrong_guess_deletes_the_code() {
    let cache = cache();
    let email = fresh_email("wrong");
    cache
        .set_passwordless_login_code(&email, "123456")
        .await
        .unwrap();

    for _ in 0..MACRO_PASSWORDLESS_LOGIN_CODE_MAX_WRONG_GUESSES {
        assert_eq!(
            cache
                .check_passwordless_login_code(&email, "000000")
                .await
                .unwrap(),
            PasswordlessCodeCheck::Wrong
        );
    }
    assert_eq!(
        cache
            .check_passwordless_login_code(&email, "123456")
            .await
            .unwrap(),
        PasswordlessCodeCheck::NoCode
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_wrong_guesses_still_delete_the_code_at_the_limit() {
    let cache = cache();
    let email = fresh_email("concurrent");
    cache
        .set_passwordless_login_code(&email, "123456")
        .await
        .unwrap();

    let guesses: Vec<_> = (0..32)
        .map(|n| {
            let cache = cache.clone();
            let email = email.clone();
            tokio::spawn(async move {
                cache
                    .check_passwordless_login_code(&email, &format!("{n:06}"))
                    .await
                    .unwrap()
            })
        })
        .collect();
    let mut wrong = 0;
    for guess in guesses {
        if guess.await.unwrap() == PasswordlessCodeCheck::Wrong {
            wrong += 1;
        }
    }

    assert_eq!(wrong, MACRO_PASSWORDLESS_LOGIN_CODE_MAX_WRONG_GUESSES);
    assert_eq!(
        cache
            .check_passwordless_login_code(&email, "123456")
            .await
            .unwrap(),
        PasswordlessCodeCheck::NoCode
    );
}

#[tokio::test]
async fn a_new_code_starts_without_wrong_guesses() {
    let cache = cache();
    let email = fresh_email("reset");
    cache
        .set_passwordless_login_code(&email, "123456")
        .await
        .unwrap();
    for _ in 0..MACRO_PASSWORDLESS_LOGIN_CODE_MAX_WRONG_GUESSES - 1 {
        cache
            .check_passwordless_login_code(&email, "000000")
            .await
            .unwrap();
    }

    cache
        .set_passwordless_login_code(&email, "654321")
        .await
        .unwrap();
    cache
        .check_passwordless_login_code(&email, "000000")
        .await
        .unwrap();

    assert_eq!(
        cache
            .check_passwordless_login_code(&email, "654321")
            .await
            .unwrap(),
        PasswordlessCodeCheck::Matches
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn concurrent_code_attempts_each_get_their_own_count() {
    let cache = cache();
    let email = fresh_email("count");

    let attempts: Vec<_> = (0..20)
        .map(|_| {
            let cache = cache.clone();
            let email = email.clone();
            tokio::spawn(async move { cache.count_code_attempt(&email, 60).await.unwrap() })
        })
        .collect();
    let mut counts = Vec::new();
    for attempt in attempts {
        counts.push(attempt.await.unwrap());
    }
    counts.sort_unstable();

    assert_eq!(counts, (1..=20).collect::<Vec<u64>>());
}
