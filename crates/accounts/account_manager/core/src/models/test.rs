use chrono::{Duration, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;

fn active(claimed_ago: Duration) -> AccountManagerGrant {
    let now = Utc::now();
    AccountManagerGrant {
        id: Uuid::now_v7(),
        managed_user_id: MacroUserIdStr::parse_from_str("macro|person@example.com").unwrap(),
        manager_user_id: MacroUserIdStr::parse_from_str("macro|agent@example.com").unwrap(),
        requested_by: AccountManagerRole::Manager,
        status: AccountManagerGrantStatus::Active,
        expires_at: Some(now + Duration::days(20)),
        idle_expires_at: None,
        created_at: now - claimed_ago,
        approved_at: Some(now - claimed_ago),
        renewed_at: None,
        claimed_at: Some(now - claimed_ago),
        last_used_at: None,
        manager_profile: None,
        scopes: ScopeSet::ALL,
    }
}

#[test]
fn active_access_within_both_deadlines_stays_active() {
    let grant = active(Duration::days(1)).at(Utc::now());

    assert_eq!(grant.status, AccountManagerGrantStatus::Active);
    assert!(grant.idle_expires_at.is_some());
}

#[test]
fn active_access_past_its_absolute_expiry_reads_as_expired() {
    let mut grant = active(Duration::days(1));
    grant.expires_at = Some(Utc::now() - Duration::seconds(1));

    let grant = grant.at(Utc::now());

    assert_eq!(grant.status, AccountManagerGrantStatus::Expired);
    assert!(grant.is_renewable());
}

#[test]
fn access_without_an_expiry_reads_as_expired() {
    let mut grant = active(Duration::days(1));
    grant.expires_at = None;

    assert_eq!(
        grant.at(Utc::now()).status,
        AccountManagerGrantStatus::Expired
    );
}

#[test]
fn access_claimed_but_never_used_goes_idle_a_week_after_the_claim() {
    let fresh = active(Duration::days(6)).at(Utc::now());
    let idle = active(Duration::days(8)).at(Utc::now());

    assert_eq!(fresh.status, AccountManagerGrantStatus::Active);
    assert_eq!(idle.status, AccountManagerGrantStatus::Expired);
}

#[test]
fn the_latest_use_or_renewal_restarts_the_idle_clock() {
    let now = Utc::now();
    let mut used = active(Duration::days(8));
    used.last_used_at = Some(now - Duration::days(2));
    let mut renewed = active(Duration::days(8));
    renewed.renewed_at = Some(now - Duration::days(1));

    let used = used.at(now);
    let renewed = renewed.at(now);

    assert_eq!(used.status, AccountManagerGrantStatus::Active);
    assert_eq!(
        used.idle_expires_at,
        Some(now - Duration::days(2) + IDLE_WINDOW)
    );
    assert_eq!(renewed.status, AccountManagerGrantStatus::Active);
    assert_eq!(
        renewed.idle_expires_at,
        Some(now - Duration::days(1) + IDLE_WINDOW)
    );
}

#[test]
fn only_active_access_has_an_idle_deadline() {
    let mut revoked = active(Duration::days(1));
    revoked.status = AccountManagerGrantStatus::Revoked;

    let revoked = revoked.at(Utc::now());

    assert_eq!(revoked.status, AccountManagerGrantStatus::Revoked);
    assert_eq!(revoked.idle_expires_at, None);
    assert!(!revoked.is_renewable());
}

#[test]
fn a_lapsed_approval_is_expired_but_not_renewable() {
    let mut approval = active(Duration::hours(25));
    approval.status = AccountManagerGrantStatus::Approved;
    approval.claimed_at = None;
    approval.expires_at = Some(Utc::now() - Duration::hours(1));

    let approval = approval.at(Utc::now());

    assert_eq!(approval.status, AccountManagerGrantStatus::Expired);
    assert!(!approval.is_renewable());
}

#[test]
fn request_limits() {
    let under = RequestLoad {
        recent_by_requester: REQUESTS_PER_WINDOW - 1,
        pending_for_target: PENDING_PER_TARGET - 1,
        pair_pending: false,
    };
    let busy_requester = RequestLoad {
        recent_by_requester: REQUESTS_PER_WINDOW,
        ..under
    };
    let busy_target = RequestLoad {
        pending_for_target: PENDING_PER_TARGET,
        ..under
    };
    let repeat = RequestLoad {
        recent_by_requester: REQUESTS_PER_WINDOW + 10,
        pending_for_target: PENDING_PER_TARGET + 10,
        pair_pending: true,
    };

    assert_eq!(under.refusal(), None);
    assert!(busy_requester.refusal().is_some());
    assert!(busy_target.refusal().is_some());
    assert_eq!(repeat.refusal(), None);
}
