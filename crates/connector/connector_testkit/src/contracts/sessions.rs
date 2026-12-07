//! The `SessionRepo` contract.

use std::collections::BTreeSet;

use connector_core::model::{
    Account, AccountId, ConnectTarget, Connection, ConnectionId, Error, FlowState, MacroUserId,
    ProviderId, Scope, SessionId, SessionOutcome, Status, StoredSession,
};
use connector_core::ports::outbound::SessionRepo;
use futures::future::join_all;
use url::Url;

use super::support::{LATER, WINDOW, same_outcome, same_session, user};

/// `pending` finds only pending sessions; `finish` wins once and then is
/// `Invalid`; `outcome` is `NotFound` for another user; `set_state` round-trips;
/// `overdue` lists pending sessions past `now`, at most `limit`.
///
/// In detail, case by case (each panics as `session_repo/<case>`):
///
/// - `create`: a created session reads back from `pending` field for field,
///   even after its `expires_at` (the repo doesn't judge time; the core
///   does); a missing one is `NotFound`.
/// - `duplicate`: creating an ID that exists is refused and keeps the original.
/// - `set_state`: the new state reads back and nothing else changes; a
///   missing session is `NotFound`.
/// - `finish_once`: the first `finish` wins: `pending` is `NotFound` after
///   it, a second `finish` is `Invalid` and changes nothing, and a late
///   `set_state` doesn't make the session pending again.
/// - `outcomes`: `Pending` before finishing, then each of `Connected`,
///   `Failed` and `Expired` reads back as stored.
/// - `owner_only`: `outcome` for another user, or for a missing session, is
///   `NotFound`, pending or finished.
/// - `finish_race`: of concurrent `finish` calls exactly one wins; the rest
///   are `Invalid`.
/// - `overdue`: pending sessions with `expires_at < now` (strictly: a session
///   isn't overdue at its expiry second), at most `limit`, never finished
///   ones; a finished session drops out.
pub async fn session_repo<R: SessionRepo + ?Sized>(repo: &R) {
    create(repo).await;
    duplicate(repo).await;
    set_state(repo).await;
    swap_state(repo).await;
    finish_once(repo).await;
    outcomes(repo).await;
    owner_only(repo).await;
    finish_race(repo).await;
    overdue(repo).await;
}

/// A pending session `id` for `user`, expiring at `expires_at`.
fn session(user: &MacroUserId, id: &str, expires_at: u64) -> StoredSession {
    StoredSession {
        id: SessionId(id.into()),
        user: user.clone(),
        target: ConnectTarget::Provider(ProviderId("acme".into())),
        scopes: vec![Scope("read".into()), Scope("write".into())],
        callback_url: url("https://app.example.com/connected?from=contract"),
        state: FlowState(format!("state of {id}").into_bytes()),
        expires_at,
        outcome: SessionOutcome::Pending,
    }
}

fn url(s: &str) -> Url {
    Url::parse(s).unwrap_or_else(|e| panic!("{s} is not a URL: {e}"))
}

fn connection(user: &MacroUserId, id: &str) -> Connection {
    Connection {
        id: ConnectionId(id.into()),
        user: user.clone(),
        provider: ProviderId("acme".into()),
        account: Account {
            id: AccountId("acct-1".into()),
            label: "Acme workspace".into(),
        },
        scopes: vec![Scope("read".into())],
        status: Status::Active,
    }
}

async fn created<R: SessionRepo + ?Sized>(repo: &R, case: &str, s: StoredSession) {
    let id = s.id.0.clone();
    repo.create(s)
        .await
        .unwrap_or_else(|e| panic!("session_repo/{case}: create({id}) failed: {e}"));
}

async fn pending_of<R: SessionRepo + ?Sized>(
    repo: &R,
    case: &str,
    id: &SessionId,
) -> StoredSession {
    repo.pending(id)
        .await
        .unwrap_or_else(|e| panic!("session_repo/{case}: pending({}) failed: {e}", id.0))
}

async fn outcome_of<R: SessionRepo + ?Sized>(
    repo: &R,
    case: &str,
    user: &MacroUserId,
    id: &SessionId,
) -> SessionOutcome {
    repo.outcome(user, id)
        .await
        .unwrap_or_else(|e| panic!("session_repo/{case}: outcome({}) failed: {e}", id.0))
}

async fn finished<R: SessionRepo + ?Sized>(
    repo: &R,
    case: &str,
    id: &SessionId,
    outcome: SessionOutcome,
) {
    repo.finish(id, outcome)
        .await
        .unwrap_or_else(|e| panic!("session_repo/{case}: finish({}) failed: {e}", id.0));
}

async fn create<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "create";
    let alice = user("session-create-alice@example.com");
    let provider = session(&alice, "sess_create_1", LATER);
    let mut mcp = session(&alice, "sess_create_2", LATER);
    mcp.target = ConnectTarget::McpServer(url("https://mcp.example.com/v1/mcp?tenant=7"));
    mcp.scopes = Vec::new();
    mcp.state = FlowState::default();
    let mut stale = session(&alice, "sess_create_3", 1);
    stale.state = FlowState(vec![0, 255, 0, 1]);

    for s in [provider, mcp, stale.clone()] {
        created(repo, CASE, s.clone()).await;
        let read = pending_of(repo, CASE, &s.id).await;
        assert!(
            same_session(&read, &s),
            "session_repo/{CASE}: pending must return the session as created, got {read:?} \
             for {s:?}"
        );
    }
    let missing = repo.pending(&SessionId("sess_create_nope".into())).await;
    assert!(
        matches!(missing, Err(Error::NotFound)),
        "session_repo/{CASE}: pending of a missing session must be NotFound, got {missing:?}"
    );
    // Out of the way of the overdue case.
    finished(repo, CASE, &stale.id, SessionOutcome::Expired).await;
}

async fn duplicate<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "duplicate";
    let alice = user("session-duplicate-alice@example.com");
    let mallory = user("session-duplicate-mallory@example.com");
    let original = session(&alice, "sess_dup_1", LATER);
    created(repo, CASE, original.clone()).await;

    let mut copy = session(&mallory, "sess_dup_1", LATER + 1);
    copy.callback_url = url("https://evil.example.com/");
    let result = repo.create(copy).await;
    assert!(
        result.is_err(),
        "session_repo/{CASE}: creating an existing ID must be refused, got {result:?}"
    );
    let read = pending_of(repo, CASE, &original.id).await;
    assert!(
        same_session(&read, &original),
        "session_repo/{CASE}: a refused create must keep the original, got {read:?}"
    );
}

async fn set_state<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "set_state";
    let alice = user("session-state-alice@example.com");
    let start = session(&alice, "sess_state_1", LATER);
    created(repo, CASE, start.clone()).await;

    for state in [
        FlowState(b"verifier=abc;state=xyz".to_vec()),
        FlowState(vec![0, 1, 2, 255, 0]),
        FlowState::default(),
    ] {
        repo.set_state(&start.id, state.clone())
            .await
            .unwrap_or_else(|e| panic!("session_repo/{CASE}: set_state failed: {e}"));
        let read = pending_of(repo, CASE, &start.id).await;
        let mut expected = start.clone();
        expected.state = state;
        assert!(
            same_session(&read, &expected),
            "session_repo/{CASE}: set_state must change the state only, got {read:?}"
        );
    }
    let missing = repo
        .set_state(
            &SessionId("sess_state_nope".into()),
            FlowState(b"x".to_vec()),
        )
        .await;
    assert!(
        matches!(missing, Err(Error::NotFound)),
        "session_repo/{CASE}: set_state of a missing session must be NotFound, got {missing:?}"
    );
}

async fn swap_state<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "swap_state";
    let alice = user("session-swap-alice@example.com");
    let start = session(&alice, "sess_swap_1", LATER);
    created(repo, CASE, start.clone()).await;
    let first = FlowState(b"spent by the first".to_vec());
    let second = FlowState(b"spent by the second".to_vec());

    // Two swaps from the same state, one after the other: only the first wins.
    let won = repo
        .swap_state(&start.id, &start.state, first.clone())
        .await;
    assert_eq!(
        won,
        Ok(true),
        "session_repo/{CASE}: a swap from the current state must win"
    );
    let lost = repo
        .swap_state(&start.id, &start.state, second.clone())
        .await;
    assert_eq!(
        lost,
        Ok(false),
        "session_repo/{CASE}: a swap from a stale state must lose"
    );
    let read = pending_of(repo, CASE, &start.id).await;
    assert_eq!(
        read.state, first,
        "session_repo/{CASE}: a lost swap must change nothing"
    );

    // At once: exactly one of many wins, and its state is the one kept.
    let racing = session(&alice, "sess_swap_2", LATER);
    created(repo, CASE, racing.clone()).await;
    let states: Vec<FlowState> = (0..8u8).map(|i| FlowState(vec![b'r', i])).collect();
    let results = futures::future::join_all(
        states
            .iter()
            .map(|new| repo.swap_state(&racing.id, &racing.state, new.clone())),
    )
    .await;
    let winners: Vec<&FlowState> = results
        .iter()
        .zip(&states)
        .filter_map(|(r, s)| matches!(r, Ok(true)).then_some(s))
        .collect();
    assert_eq!(
        winners.len(),
        1,
        "session_repo/{CASE}: exactly one of racing swaps must win, got {results:?}"
    );
    assert!(
        results.iter().all(Result::is_ok),
        "session_repo/{CASE}: racing swaps must not fail, got {results:?}"
    );
    let read = pending_of(repo, CASE, &racing.id).await;
    assert_eq!(
        &read.state, winners[0],
        "session_repo/{CASE}: the winner's state is kept"
    );

    // A missing or finished session is NotFound.
    let missing = repo
        .swap_state(
            &SessionId("sess_swap_nope".into()),
            &start.state,
            second.clone(),
        )
        .await;
    assert_eq!(
        missing,
        Err(Error::NotFound),
        "session_repo/{CASE}: swapping a missing session must be NotFound"
    );
    repo.finish(&start.id, SessionOutcome::Expired)
        .await
        .unwrap_or_else(|e| panic!("session_repo/{CASE}: finish failed: {e}"));
    let finished = repo.swap_state(&start.id, &first, second).await;
    assert_eq!(
        finished,
        Err(Error::NotFound),
        "session_repo/{CASE}: swapping a finished session must be NotFound"
    );
}

async fn finish_once<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "finish_once";
    let alice = user("session-finish-alice@example.com");
    let s = session(&alice, "sess_finish_1", LATER);
    created(repo, CASE, s.clone()).await;
    let connected = SessionOutcome::Connected(connection(&alice, "conn_finish_1"));

    finished(repo, CASE, &s.id, connected.clone()).await;
    let pending = repo.pending(&s.id).await;
    assert!(
        matches!(pending, Err(Error::NotFound)),
        "session_repo/{CASE}: a finished session must not be pending, got {pending:?}"
    );

    let again = repo
        .finish(
            &s.id,
            SessionOutcome::Failed {
                reason: "replayed callback".into(),
            },
        )
        .await;
    assert!(
        matches!(again, Err(Error::Invalid(_))),
        "session_repo/{CASE}: a second finish must be Invalid, got {again:?}"
    );
    let _late = repo.set_state(&s.id, FlowState(b"late".to_vec())).await;
    let pending = repo.pending(&s.id).await;
    assert!(
        matches!(pending, Err(Error::NotFound)),
        "session_repo/{CASE}: set_state must not make a finished session pending, got {pending:?}"
    );
    let outcome = outcome_of(repo, CASE, &alice, &s.id).await;
    assert!(
        same_outcome(&outcome, &connected),
        "session_repo/{CASE}: the first finish's outcome must stand, got {outcome:?}"
    );
}

async fn outcomes<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "outcomes";
    let alice = user("session-outcomes-alice@example.com");
    let ends = [
        SessionOutcome::Connected(connection(&alice, "conn_outcomes_1")),
        SessionOutcome::Failed {
            reason: "access_denied: the user declined".into(),
        },
        SessionOutcome::Expired,
    ];
    for (i, end) in ends.into_iter().enumerate() {
        let s = session(&alice, &format!("sess_outcomes_{i}"), LATER);
        created(repo, CASE, s.clone()).await;
        let before = outcome_of(repo, CASE, &alice, &s.id).await;
        assert!(
            matches!(before, SessionOutcome::Pending),
            "session_repo/{CASE}: an unfinished session's outcome is Pending, got {before:?}"
        );
        finished(repo, CASE, &s.id, end.clone()).await;
        let after = outcome_of(repo, CASE, &alice, &s.id).await;
        assert!(
            same_outcome(&after, &end),
            "session_repo/{CASE}: outcome must read back as finished, got {after:?} for {end:?}"
        );
    }
}

async fn owner_only<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "owner_only";
    let alice = user("session-owner-alice@example.com");
    let bob = user("session-owner-bob@example.com");
    let open = session(&alice, "sess_owner_1", LATER);
    let done = session(&alice, "sess_owner_2", LATER);
    created(repo, CASE, open.clone()).await;
    created(repo, CASE, done.clone()).await;
    finished(
        repo,
        CASE,
        &done.id,
        SessionOutcome::Connected(connection(&alice, "conn_owner_1")),
    )
    .await;

    for id in [&open.id, &done.id] {
        let theirs = repo.outcome(&bob, id).await;
        assert!(
            matches!(theirs, Err(Error::NotFound)),
            "session_repo/{CASE}: outcome of another user's session must be NotFound, \
             got {theirs:?}"
        );
    }
    let missing = repo
        .outcome(&alice, &SessionId("sess_owner_nope".into()))
        .await;
    assert!(
        matches!(missing, Err(Error::NotFound)),
        "session_repo/{CASE}: outcome of a missing session must be NotFound, got {missing:?}"
    );
}

async fn finish_race<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "finish_race";
    let alice = user("session-race-alice@example.com");
    let s = session(&alice, "sess_race_1", LATER);
    created(repo, CASE, s.clone()).await;
    let ends: Vec<SessionOutcome> = (0..8)
        .map(|i| SessionOutcome::Failed {
            reason: format!("attempt {i}"),
        })
        .collect();
    let results = join_all(ends.iter().map(|end| repo.finish(&s.id, end.clone()))).await;

    let mut winners = Vec::new();
    for (result, end) in results.iter().zip(&ends) {
        match result {
            Ok(()) => winners.push(end),
            Err(Error::Invalid(_)) => {}
            Err(e) => panic!("session_repo/{CASE}: a losing finish must be Invalid, got {e:?}"),
        }
    }
    assert_eq!(
        winners.len(),
        1,
        "session_repo/{CASE}: exactly one of concurrent finishes may win, got {results:?}"
    );
    let outcome = outcome_of(repo, CASE, &alice, &s.id).await;
    assert!(
        same_outcome(&outcome, winners[0]),
        "session_repo/{CASE}: the winner's outcome must stand, got {outcome:?}"
    );
}

async fn overdue<R: SessionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "overdue";
    let olive = user("session-overdue-olive@example.com");
    let now = WINDOW;
    let sessions = [
        ("sess_overdue_1", now - 1, None),
        ("sess_overdue_2", now, None),
        ("sess_overdue_3", now - 500, None),
        ("sess_overdue_4", now - 100, Some(SessionOutcome::Expired)),
        (
            "sess_overdue_5",
            now - 50,
            Some(SessionOutcome::Connected(connection(
                &olive,
                "conn_overdue_5",
            ))),
        ),
        ("sess_overdue_6", now + 10, None),
    ];
    for (id, expires_at, end) in sessions {
        let s = session(&olive, id, expires_at);
        created(repo, CASE, s.clone()).await;
        if let Some(end) = end {
            finished(repo, CASE, &s.id, end).await;
        }
    }

    let ids = |names: &[&str]| -> BTreeSet<SessionId> {
        names.iter().map(|n| SessionId((*n).into())).collect()
    };
    let overdue = async |at: u64, limit: usize| -> Vec<SessionId> {
        repo.overdue(at, limit)
            .await
            .unwrap_or_else(|e| panic!("session_repo/{CASE}: overdue failed: {e}"))
    };

    let got: BTreeSet<SessionId> = overdue(now, 10).await.into_iter().collect();
    assert_eq!(
        got,
        ids(&["sess_overdue_1", "sess_overdue_3"]),
        "session_repo/{CASE}: overdue(now) lists pending sessions with expires_at < now, \
         not one expiring at now, nor finished ones"
    );
    let one = overdue(now, 1).await;
    assert!(
        one.len() == 1 && ids(&["sess_overdue_1", "sess_overdue_3"]).contains(&one[0]),
        "session_repo/{CASE}: overdue(now, 1) lists one overdue session, got {one:?}"
    );
    assert!(
        overdue(now, 0).await.is_empty(),
        "session_repo/{CASE}: overdue(now, 0) lists nothing"
    );
    let got: BTreeSet<SessionId> = overdue(now + 1, 10).await.into_iter().collect();
    assert_eq!(
        got,
        ids(&["sess_overdue_1", "sess_overdue_2", "sess_overdue_3"]),
        "session_repo/{CASE}: a session is overdue from the second after its expiry"
    );

    finished(
        repo,
        CASE,
        &SessionId("sess_overdue_1".into()),
        SessionOutcome::Expired,
    )
    .await;
    let got: BTreeSet<SessionId> = overdue(now, 10).await.into_iter().collect();
    assert_eq!(
        got,
        ids(&["sess_overdue_3"]),
        "session_repo/{CASE}: a finished session is no longer overdue"
    );
}
