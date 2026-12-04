//! Fingerprint lookups during a pass: only for new UIDs, in bounded batches,
//! and a failed lookup never invents a second identity.
use super::fake_server::FakeMessage;
use super::sync_cost::{fixture, inbox};
use super::*;
use crate::domain::inbound::ImapMailbox;

#[tokio::test]
async fn fingerprint_lookup_failure_cannot_create_a_second_identity() {
    let fixture = fixture(inbox(1));
    fixture
        .engine
        .sync_now(fixture.binding, SyncScope::All)
        .await
        .unwrap();
    fixture.server.with(|s| {
        let message = s.expunge("INBOX", 1);
        s.append("INBOX", message);
    });
    let before = fixture.repository.state.lock().unwrap().clone();
    fixture
        .repository
        .fingerprint_failure
        .store(true, Ordering::Release);
    assert!(matches!(
        fixture
            .engine
            .sync_now(fixture.binding, SyncScope::All)
            .await,
        Err(Error::ConnectionUnavailable)
    ));
    assert_eq!(
        fixture.repository.state.lock().unwrap().locations,
        before.locations
    );
}

#[tokio::test]
async fn fingerprint_lookups_are_batched_and_keep_live_copies_separate() {
    let fixture = fixture(inbox(1));
    fixture
        .engine
        .sync_now(fixture.binding, SyncScope::All)
        .await
        .unwrap();
    let original = fixture.repository.state.lock().unwrap().locations[0]
        .message_id
        .clone();
    // The message moves within the folder, and 501 different messages arrive with it.
    fixture.server.with(|s| {
        let message = s.expunge("INBOX", 1);
        s.append("INBOX", message);
        for n in 2..=502 {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    fixture.repository.fingerprint_calls.lock().unwrap().clear();
    fixture
        .engine
        .sync_now(fixture.binding, SyncScope::All)
        .await
        .unwrap();
    let calls = fixture.repository.fingerprint_calls.lock().unwrap().clone();
    assert!(calls.iter().all(|batch| *batch <= 500), "{calls:?}");
    {
        let state = fixture.repository.state.lock().unwrap();
        let live = state
            .locations
            .iter()
            .filter(|l| l.vanished_at.is_none())
            .collect::<Vec<_>>();
        assert_eq!(live.iter().filter(|l| l.message_id == original).count(), 1);
        assert_eq!(live.len(), 502);
    }
    // A copy keeps its own identity.
    fixture.server.with(|s| {
        let copy = s.folders["INBOX"].messages.values().next().unwrap().clone();
        s.append("INBOX", copy);
    });
    fixture
        .engine
        .sync_now(fixture.binding, SyncScope::All)
        .await
        .unwrap();
    let state = fixture.repository.state.lock().unwrap();
    let live = state
        .locations
        .iter()
        .filter(|l| l.vanished_at.is_none())
        .collect::<Vec<_>>();
    assert_eq!(live.iter().filter(|l| l.message_id == original).count(), 1);
    assert_eq!(live.len(), 503);
}

#[tokio::test]
async fn unchanged_uids_do_not_hash_or_lookup_old_messages_again() {
    let fixture = fixture(inbox(3));
    fixture
        .engine
        .sync_now(fixture.binding, SyncScope::All)
        .await
        .unwrap();
    assert_eq!(
        *fixture.repository.fingerprint_calls.lock().unwrap(),
        vec![3]
    );
    fixture.repository.fingerprint_calls.lock().unwrap().clear();
    fixture
        .engine
        .sync_now(fixture.binding, SyncScope::All)
        .await
        .unwrap();
    assert!(
        fixture
            .repository
            .fingerprint_calls
            .lock()
            .unwrap()
            .is_empty()
    );
}
