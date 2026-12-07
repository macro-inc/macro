use std::sync::atomic::Ordering;

use crate::model::{Error, Event, RevokeOutcome};
use crate::ports::inbound::{Connections, Proxy};
use crate::service::testing::{Harness, Setup, get, issuing_client, user};

#[tokio::test]
async fn list_and_get_show_only_the_users_own() {
    let h = Harness::new();
    let (ada, ben) = (user("ada"), user("ben"));
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    assert_eq!(h.service.list(&ada).await.unwrap().len(), 1);
    assert_eq!(h.service.get(&ada, &id).await.map(|c| c.id), Ok(id.clone()));
    assert_eq!(h.service.list(&ben).await, Ok(vec![]));
    assert_eq!(h.service.get(&ben, &id).await, Err(Error::NotFound));
    assert_eq!(h.service.disconnect(&ben, &id).await, Err(Error::NotFound));
    assert!(h.revoker.revoked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn disconnect_revokes_with_the_issuing_client_then_deletes_and_tells_macro() {
    let h = Harness::new();
    let ada = user("ada");
    let id = h.stored(&ada, "c1", "alice-1", None).await;
    assert_eq!(
        h.service.disconnect(&ada, &id).await,
        Ok(RevokeOutcome::Revoked)
    );
    let revoked = h.revoker.revoked.lock().unwrap().clone();
    assert_eq!(revoked.len(), 1);
    assert_eq!(revoked[0].0, "alice-1");
    assert_eq!(issuing_client(&revoked[0].1), Some("acme-client"));
    assert!(h.repo.rows.lock().unwrap().is_empty());
    assert_eq!(
        h.events(),
        vec![Event::Disconnected {
            user: ada.clone(),
            connection: id.clone(),
            revoke: Some(RevokeOutcome::Revoked),
        }]
    );
    assert_eq!(h.service.get(&ada, &id).await, Err(Error::NotFound));
    let res = h.service.call(&ada, &id, get("/v1/x")).await;
    assert_eq!(res.map(|r| r.status()), Err(Error::NotFound));
    assert_eq!(h.service.disconnect(&ada, &id).await, Err(Error::NotFound));
    assert_eq!(h.events().len(), 1);
}

#[tokio::test]
async fn a_failed_or_impossible_revoke_still_deletes() {
    for (revoker, fail, broken_vault, want) in [
        (true, true, false, RevokeOutcome::Failed),
        (false, false, false, RevokeOutcome::NotRevocable),
        (true, false, true, RevokeOutcome::Failed),
    ] {
        let h = Harness::with(Setup {
            revoker,
            ..Setup::default()
        });
        h.revoker.fail.store(fail, Ordering::SeqCst);
        h.vault.broken.store(broken_vault, Ordering::SeqCst);
        let ada = user("ada");
        let id = h.stored(&ada, "c1", "alice-1", None).await;
        assert_eq!(h.service.disconnect(&ada, &id).await, Ok(want));
        assert!(h.repo.rows.lock().unwrap().is_empty());
        assert_eq!(
            h.events(),
            vec![Event::Disconnected {
                user: ada.clone(),
                connection: id.clone(),
                revoke: Some(want),
            }]
        );
    }
}
