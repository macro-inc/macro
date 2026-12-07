//! The `ConnectionRepo` contract.

use std::collections::BTreeMap;

use connector_core::model::{
    Account, AccountId, ClientId, Connection, ConnectionConfig, ConnectionId, Error, MacroUserId,
    ProviderId, Scope, Sealed, Status, StoredConnection,
};
use connector_core::ports::outbound::ConnectionRepo;
use futures::future::join_all;

use super::support::{LATER, WINDOW, same_row, same_row_but_version, user};

/// `get` and `list` see only the owner's rows (another user's is `NotFound`);
/// `upsert` keeps the `ConnectionId` of the row with the same (user, provider,
/// account) and makes a new row for a new account; `swap_sealed` succeeds only
/// at the current version and bumps it; `set_status`, `delete`; `expiring`
/// returns only active rows expiring before the bound, oldest first, at most
/// `limit`.
///
/// In detail, case by case (each panics as `connection_repo/<case>`):
///
/// - `insert`: a new row is stored as given, under the caller's
///   `ConnectionId`, and `upsert` returns it. Its version is the repo's own
///   starting value, whatever the caller's row said.
/// - `ownership`: another user's row is `NotFound` to `get`, absent from
///   `list`, and `swap_sealed`, `set_status` and `delete` on it answer
///   exactly as they do for an ID that doesn't exist, and change nothing.
/// - `reconnect_keeps_id`: an upsert matching (user, provider, account ID)
///   keeps the stored `ConnectionId`, takes every other field from the new
///   row (label, scopes, status, config, sealed, client, expiry) and has a
///   higher version.
/// - `new_account`: another account, the same account at another provider,
///   or the same account for another user each make a new row.
/// - `id_clash`: a new row whose ID another row already has is refused and
///   changes nothing (a primary key clash).
/// - `upsert_race`: concurrent upserts of one account leave one row.
/// - `swap_sealed`: only at the current version; a swap replaces the sealed
///   value and expiry (`None` clears it), bumps the version by exactly one and
///   touches nothing else; a stale or future version is `Ok(false)` and
///   changes nothing.
/// - `swap_race`: of concurrent swaps at one version exactly one wins.
/// - `set_status`: changes the status only, not the version.
/// - `delete`: the row is gone; reconnecting the account afterwards makes a
///   new row under the new ID.
/// - `expiring`: active rows with `expires_at < before` (strictly), across
///   users, oldest expiry first, at most `limit`; a swap's new expiry and a
///   status change move rows in and out.
pub async fn connection_repo<R: ConnectionRepo + ?Sized>(repo: &R) {
    insert(repo).await;
    ownership(repo).await;
    reconnect_keeps_id(repo).await;
    new_account(repo).await;
    id_clash(repo).await;
    upsert_race(repo).await;
    swap_sealed(repo).await;
    swap_race(repo).await;
    set_status(repo).await;
    delete(repo).await;
    expiring(repo).await;
}

/// A row for `user` at `provider` with account `account`, under ID `id`.
fn row(user: &MacroUserId, id: &str, provider: &str, account: &str) -> StoredConnection {
    StoredConnection {
        connection: Connection {
            id: ConnectionId(id.into()),
            user: user.clone(),
            provider: ProviderId(provider.into()),
            account: Account {
                id: AccountId(account.into()),
                label: format!("{account}@example.com"),
            },
            scopes: vec![Scope("read".into()), Scope("write".into())],
            status: Status::Active,
        },
        config: ConnectionConfig(BTreeMap::from([
            ("region".to_owned(), "eu-west-1".to_owned()),
            ("shop".to_owned(), format!("{account}-shop")),
        ])),
        sealed: Sealed(format!("sealed:{id}").into_bytes()),
        client: Some(ClientId("client-current".into())),
        expires_at: Some(LATER),
        issued_at: Some(LATER - 3_600),
        version: 0,
    }
}

async fn stored<R: ConnectionRepo + ?Sized>(
    repo: &R,
    case: &str,
    user: &MacroUserId,
    id: &ConnectionId,
) -> StoredConnection {
    repo.get(user, id)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{case}: get({}) failed: {e}", id.0))
}

async fn upserted<R: ConnectionRepo + ?Sized>(
    repo: &R,
    case: &str,
    row: StoredConnection,
) -> StoredConnection {
    let id = row.connection.id.0.clone();
    repo.upsert(row)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{case}: upsert({id}) failed: {e}"))
}

async fn listed<R: ConnectionRepo + ?Sized>(
    repo: &R,
    case: &str,
    user: &MacroUserId,
) -> Vec<Connection> {
    let mut list = repo
        .list(user)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{case}: list failed: {e}"));
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

async fn insert<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "insert";
    let alice = user("insert-alice@example.com");

    let mut full = row(&alice, "conn_insert_1", "acme", "acct-1");
    full.sealed = Sealed(vec![0, 255, 1, 254, 0, 0, 7]);
    full.connection.scopes = vec![Scope("z.write".into()), Scope("a.read".into())];
    full.version = 0;
    let mut bare = row(&alice, "conn_insert_2", "acme", "acct-2");
    bare.config = ConnectionConfig::default();
    bare.connection.scopes = Vec::new();
    bare.client = None;
    bare.expires_at = None;
    bare.version = 99;

    let mut versions = Vec::new();
    for given in [full, bare] {
        let returned = upserted(repo, CASE, given.clone()).await;
        assert!(
            same_row_but_version(&returned, &given),
            "connection_repo/{CASE}: upsert of a new row must return it as given, \
             got {returned:?} for {given:?}"
        );
        let read = stored(repo, CASE, &alice, &given.connection.id).await;
        assert!(
            same_row(&read, &returned),
            "connection_repo/{CASE}: get must return what upsert returned, \
             got {read:?}, upsert said {returned:?}"
        );
        versions.push(returned.version);
    }
    assert!(
        versions.windows(2).all(|w| w[0] == w[1]),
        "connection_repo/{CASE}: new rows must start at the repo's own version, \
         not the caller's; got {versions:?} for rows given 0 and 99"
    );

    let ids: Vec<ConnectionId> = listed(repo, CASE, &alice)
        .await
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(
        ids,
        vec![
            ConnectionId("conn_insert_1".into()),
            ConnectionId("conn_insert_2".into())
        ],
        "connection_repo/{CASE}: list must return both of the user's rows"
    );

    let missing = repo
        .get(&alice, &ConnectionId("conn_insert_nope".into()))
        .await;
    assert!(
        matches!(missing, Err(Error::NotFound)),
        "connection_repo/{CASE}: get of a missing ID must be NotFound, got {missing:?}"
    );
}

async fn ownership<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "ownership";
    let alice = user("ownership-alice@example.com");
    let bob = user("ownership-bob@example.com");
    let id = ConnectionId("conn_ownership_1".into());
    let nowhere = ConnectionId("conn_ownership_nowhere".into());
    let before = upserted(repo, CASE, row(&alice, &id.0, "acme", "acct-1")).await;

    let got = repo.get(&bob, &id).await;
    assert!(
        matches!(got, Err(Error::NotFound)),
        "connection_repo/{CASE}: get by another user must be NotFound, got {got:?}"
    );
    assert!(
        listed(repo, CASE, &bob).await.is_empty(),
        "connection_repo/{CASE}: list must not show another user's rows"
    );

    let stolen = || Sealed(b"stolen".to_vec());
    let foreign = repo
        .swap_sealed(&bob, &id, before.version, stolen(), Some(1), None)
        .await;
    let missing = repo
        .swap_sealed(&bob, &nowhere, before.version, stolen(), Some(1), None)
        .await;
    assert!(
        !matches!(foreign, Ok(true)),
        "connection_repo/{CASE}: swap_sealed by another user must not succeed"
    );
    assert_eq!(
        foreign, missing,
        "connection_repo/{CASE}: swap_sealed on another user's row must answer as for a missing row"
    );

    let foreign = repo.set_status(&bob, &id, Status::NeedsReauth).await;
    let missing = repo.set_status(&bob, &nowhere, Status::NeedsReauth).await;
    assert_eq!(
        foreign, missing,
        "connection_repo/{CASE}: set_status on another user's row must answer as for a missing row"
    );

    let foreign = repo.delete(&bob, &id).await;
    let missing = repo.delete(&bob, &nowhere).await;
    assert_eq!(
        foreign, missing,
        "connection_repo/{CASE}: delete of another user's row must answer as for a missing row"
    );

    let after = stored(repo, CASE, &alice, &id).await;
    assert!(
        same_row(&after, &before),
        "connection_repo/{CASE}: another user's calls must change nothing, \
         row went from {before:?} to {after:?}"
    );
}

async fn reconnect_keeps_id<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "reconnect_keeps_id";
    let alice = user("reconnect-alice@example.com");
    let first = upserted(
        repo,
        CASE,
        row(&alice, "conn_reconnect_1", "acme", "acct-1"),
    )
    .await;
    repo.set_status(&alice, &first.connection.id, Status::NeedsReauth)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{CASE}: set_status failed: {e}"));

    let mut again = row(&alice, "conn_reconnect_2", "acme", "acct-1");
    again.connection.account.label = "renamed workspace".into();
    again.connection.scopes = vec![Scope("admin".into())];
    again.config = ConnectionConfig(BTreeMap::from([("cloud_id".into(), "c-9".into())]));
    again.sealed = Sealed(b"new credential".to_vec());
    again.client = Some(ClientId("client-next".into()));
    again.expires_at = Some(LATER + 60);
    again.version = first.version;
    let returned = upserted(repo, CASE, again.clone()).await;

    assert_eq!(
        returned.connection.id, first.connection.id,
        "connection_repo/{CASE}: a reconnect must keep the stored ConnectionId"
    );
    let mut expected = again.clone();
    expected.connection.id = first.connection.id.clone();
    assert!(
        same_row_but_version(&returned, &expected),
        "connection_repo/{CASE}: a reconnect must take every field from the new row, \
         got {returned:?}, expected {expected:?}"
    );
    assert!(
        returned.version > first.version,
        "connection_repo/{CASE}: a reconnect changes the credential, so the version must go \
         up from {}, got {}",
        first.version,
        returned.version
    );
    let read = stored(repo, CASE, &alice, &first.connection.id).await;
    assert!(
        same_row(&read, &returned),
        "connection_repo/{CASE}: get must return what upsert returned, got {read:?}"
    );
    let discarded = repo.get(&alice, &again.connection.id).await;
    assert!(
        matches!(discarded, Err(Error::NotFound)),
        "connection_repo/{CASE}: the reconnect's own ID must not become a row, got {discarded:?}"
    );
    assert_eq!(
        listed(repo, CASE, &alice).await,
        vec![returned.connection],
        "connection_repo/{CASE}: one account is one row"
    );
}

async fn new_account<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "new_account";
    let alice = user("new-account-alice@example.com");
    let bob = user("new-account-bob@example.com");
    let first = upserted(repo, CASE, row(&alice, "conn_newacct_1", "acme", "acct-1")).await;

    let rows = [
        row(&alice, "conn_newacct_2", "acme", "acct-2"),
        row(&alice, "conn_newacct_3", "globex", "acct-1"),
    ];
    for given in rows {
        let returned = upserted(repo, CASE, given.clone()).await;
        assert_eq!(
            returned.connection.id, given.connection.id,
            "connection_repo/{CASE}: {} at {} is a new row under its own ID",
            given.connection.account.id.0, given.connection.provider.0
        );
    }
    let theirs = upserted(repo, CASE, row(&bob, "conn_newacct_4", "acme", "acct-1")).await;
    assert_eq!(
        theirs.connection.id,
        ConnectionId("conn_newacct_4".into()),
        "connection_repo/{CASE}: the same account for another user is that user's own row"
    );

    let ids: Vec<String> = listed(repo, CASE, &alice)
        .await
        .into_iter()
        .map(|c| c.id.0)
        .collect();
    assert_eq!(
        ids,
        ["conn_newacct_1", "conn_newacct_2", "conn_newacct_3"],
        "connection_repo/{CASE}: alice has three rows"
    );
    assert_eq!(
        listed(repo, CASE, &bob).await,
        vec![theirs.connection],
        "connection_repo/{CASE}: bob sees only his row"
    );
    let unchanged = stored(repo, CASE, &alice, &first.connection.id).await;
    assert!(
        same_row(&unchanged, &first),
        "connection_repo/{CASE}: other accounts' upserts must not touch the first row"
    );
}

async fn id_clash<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "id_clash";
    let alice = user("id-clash-alice@example.com");
    let mallory = user("id-clash-mallory@example.com");
    let hers = upserted(repo, CASE, row(&alice, "conn_clash_1", "acme", "acct-1")).await;

    let mut clash = row(&mallory, "conn_clash_1", "acme", "acct-9");
    clash.sealed = Sealed(b"mallory's".to_vec());
    let result = repo.upsert(clash).await;
    assert!(
        result.is_err(),
        "connection_repo/{CASE}: a new row reusing another row's ID must be refused, \
         got {result:?}"
    );
    let after = stored(repo, CASE, &alice, &hers.connection.id).await;
    assert!(
        same_row(&after, &hers),
        "connection_repo/{CASE}: a refused upsert must not touch the other row, got {after:?}"
    );
    assert!(
        listed(repo, CASE, &mallory).await.is_empty(),
        "connection_repo/{CASE}: a refused upsert must not store anything"
    );
}

async fn upsert_race<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "upsert_race";
    let alice = user("upsert-race-alice@example.com");
    let results = join_all((0..8).map(|i| {
        let mut r = row(&alice, &format!("conn_race_{i}"), "acme", "acct-1");
        r.sealed = Sealed(format!("credential {i}").into_bytes());
        repo.upsert(r)
    }))
    .await;
    let ids: Vec<ConnectionId> = results
        .into_iter()
        .map(|r| {
            r.unwrap_or_else(|e| panic!("connection_repo/{CASE}: concurrent upsert failed: {e}"))
                .connection
                .id
        })
        .collect();
    let listed = listed(repo, CASE, &alice).await;
    assert_eq!(
        listed.len(),
        1,
        "connection_repo/{CASE}: concurrent upserts of one account must leave one row, \
         got {listed:?}"
    );
    assert!(
        ids.iter().all(|id| id == &listed[0].id),
        "connection_repo/{CASE}: every concurrent upsert must return the one row's ID, \
         got {ids:?}"
    );
}

async fn swap_sealed<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "swap_sealed";
    let alice = user("swap-alice@example.com");
    let start = upserted(repo, CASE, row(&alice, "conn_swap_1", "acme", "acct-1")).await;
    let id = start.connection.id.clone();
    let v = start.version;

    let swapped = repo
        .swap_sealed(
            &alice,
            &id,
            v,
            Sealed(b"second".to_vec()),
            Some(LATER + 1),
            Some(LATER - 359),
        )
        .await;
    assert_eq!(
        swapped,
        Ok(true),
        "connection_repo/{CASE}: a swap at the current version must succeed"
    );
    let after = stored(repo, CASE, &alice, &id).await;
    let mut expected = start.clone();
    expected.sealed = Sealed(b"second".to_vec());
    expected.expires_at = Some(LATER + 1);
    expected.issued_at = Some(LATER - 359);
    expected.version = v + 1;
    assert!(
        same_row(&after, &expected),
        "connection_repo/{CASE}: a swap replaces the sealed value, expiry and issue time, bumps the \
         version by one and keeps the rest; got {after:?}, expected {expected:?}"
    );

    for stale in [v, v + 5] {
        let refused = repo
            .swap_sealed(
                &alice,
                &id,
                stale,
                Sealed(b"stale".to_vec()),
                Some(1),
                Some(0),
            )
            .await;
        assert_eq!(
            refused,
            Ok(false),
            "connection_repo/{CASE}: a swap at version {stale} with the row at {} must be \
             Ok(false)",
            v + 1
        );
        let unchanged = stored(repo, CASE, &alice, &id).await;
        assert!(
            same_row(&unchanged, &expected),
            "connection_repo/{CASE}: a refused swap must change nothing, got {unchanged:?}"
        );
    }

    let cleared = repo
        .swap_sealed(&alice, &id, v + 1, Sealed(b"third".to_vec()), None, None)
        .await;
    assert_eq!(
        cleared,
        Ok(true),
        "connection_repo/{CASE}: a swap at the bumped version must succeed"
    );
    let after = stored(repo, CASE, &alice, &id).await;
    assert!(
        after.expires_at.is_none()
            && after.issued_at.is_none()
            && after.version == v + 2
            && after.sealed.0 == b"third",
        "connection_repo/{CASE}: a swap with no expiry or issue time clears them; got {after:?}"
    );
}

async fn swap_race<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "swap_race";
    let alice = user("swap-race-alice@example.com");
    let start = upserted(repo, CASE, row(&alice, "conn_swaprace_1", "acme", "acct-1")).await;
    let id = &start.connection.id;
    let candidates: Vec<Sealed> = (0..8)
        .map(|i| Sealed(format!("refreshed {i}").into_bytes()))
        .collect();
    let results =
        join_all(candidates.iter().map(|s| {
            repo.swap_sealed(&alice, id, start.version, s.clone(), Some(LATER + 2), None)
        }))
        .await;
    let winners: Vec<&Sealed> = results
        .iter()
        .zip(&candidates)
        .filter_map(|(r, s)| match r {
            Ok(true) => Some(s),
            Ok(false) => None,
            Err(e) => panic!("connection_repo/{CASE}: concurrent swap failed: {e}"),
        })
        .collect();
    assert_eq!(
        winners.len(),
        1,
        "connection_repo/{CASE}: exactly one of concurrent swaps at one version may win, \
         got {results:?}"
    );
    let after = stored(repo, CASE, &alice, id).await;
    assert!(
        &after.sealed == winners[0] && after.version == start.version + 1,
        "connection_repo/{CASE}: the row must hold the winner's value at the next version, \
         got {after:?}"
    );
}

async fn set_status<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "set_status";
    let alice = user("status-alice@example.com");
    let start = upserted(repo, CASE, row(&alice, "conn_status_1", "acme", "acct-1")).await;
    let id = &start.connection.id;

    for status in [Status::NeedsReauth, Status::Active] {
        repo.set_status(&alice, id, status)
            .await
            .unwrap_or_else(|e| panic!("connection_repo/{CASE}: set_status failed: {e}"));
        let after = stored(repo, CASE, &alice, id).await;
        let mut expected = start.clone();
        expected.connection.status = status;
        assert!(
            same_row(&after, &expected),
            "connection_repo/{CASE}: set_status({status:?}) must change the status and \
             nothing else (not the version), got {after:?}"
        );
        assert_eq!(
            listed(repo, CASE, &alice).await,
            vec![expected.connection],
            "connection_repo/{CASE}: list must show the new status"
        );
    }
}

async fn delete<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "delete";
    let alice = user("delete-alice@example.com");
    let gone = upserted(repo, CASE, row(&alice, "conn_delete_1", "acme", "acct-1")).await;
    let kept = upserted(repo, CASE, row(&alice, "conn_delete_2", "acme", "acct-2")).await;

    repo.delete(&alice, &gone.connection.id)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{CASE}: delete failed: {e}"));
    let got = repo.get(&alice, &gone.connection.id).await;
    assert!(
        matches!(got, Err(Error::NotFound)),
        "connection_repo/{CASE}: a deleted row must be NotFound, got {got:?}"
    );
    assert_eq!(
        listed(repo, CASE, &alice).await,
        vec![kept.connection.clone()],
        "connection_repo/{CASE}: list must drop the deleted row and keep the other"
    );
    let twice = repo.delete(&alice, &gone.connection.id).await;
    let missing = repo
        .delete(&alice, &ConnectionId("conn_delete_nowhere".into()))
        .await;
    assert_eq!(
        twice, missing,
        "connection_repo/{CASE}: deleting a deleted row must answer as for a missing one"
    );

    let back = upserted(repo, CASE, row(&alice, "conn_delete_3", "acme", "acct-1")).await;
    assert_eq!(
        back.connection.id,
        ConnectionId("conn_delete_3".into()),
        "connection_repo/{CASE}: reconnecting a deleted account makes a new row under the new ID"
    );
    assert_eq!(
        back.version, kept.version,
        "connection_repo/{CASE}: a row made after a delete starts at the starting version"
    );
}

async fn expiring<R: ConnectionRepo + ?Sized>(repo: &R) {
    const CASE: &str = "expiring";
    let erin = user("expiring-erin@example.com");
    let frank = user("expiring-frank@example.com");
    let at = |who: &MacroUserId, id: &str, account: &str, expires_at: Option<u64>| {
        let mut r = row(who, id, "acme", account);
        r.expires_at = expires_at;
        r
    };
    let before = WINDOW + 100;
    let rows = [
        at(&erin, "conn_exp_a", "a", Some(WINDOW + 30)),
        at(&frank, "conn_exp_b", "b", Some(WINDOW + 10)),
        at(&erin, "conn_exp_c", "c", Some(WINDOW + 20)),
        at(&erin, "conn_exp_d", "d", Some(WINDOW + 5)),
        at(&frank, "conn_exp_e", "e", None),
        at(&erin, "conn_exp_f", "f", Some(before)),
        at(&frank, "conn_exp_g", "g", Some(WINDOW + 200)),
    ];
    let mut stored_rows = BTreeMap::new();
    for r in rows {
        let s = upserted(repo, CASE, r).await;
        stored_rows.insert(s.connection.id.0.clone(), s);
    }
    repo.set_status(
        &erin,
        &ConnectionId("conn_exp_d".into()),
        Status::NeedsReauth,
    )
    .await
    .unwrap_or_else(|e| panic!("connection_repo/{CASE}: set_status failed: {e}"));

    let pair = |who: &MacroUserId, id: &str| (who.clone(), ConnectionId(id.into()));
    let check = async |bound: u64, limit: usize, expected: Vec<(MacroUserId, ConnectionId)>| {
        let got = repo
            .expiring(bound, limit)
            .await
            .unwrap_or_else(|e| panic!("connection_repo/{CASE}: expiring failed: {e}"));
        assert_eq!(
            got,
            expected,
            "connection_repo/{CASE}: expiring(WINDOW + {}, {limit})",
            bound - WINDOW
        );
    };

    let (a, b, c, d, f) = (
        pair(&erin, "conn_exp_a"),
        pair(&frank, "conn_exp_b"),
        pair(&erin, "conn_exp_c"),
        pair(&erin, "conn_exp_d"),
        pair(&erin, "conn_exp_f"),
    );
    check(before, 10, vec![b.clone(), c.clone(), a.clone()]).await;
    check(before, 2, vec![b.clone(), c.clone()]).await;
    check(before, 0, vec![]).await;
    check(before + 1, 10, vec![b.clone(), c.clone(), a.clone(), f]).await;

    let b_row = &stored_rows["conn_exp_b"];
    let moved = repo
        .swap_sealed(
            &frank,
            &b_row.connection.id,
            b_row.version,
            Sealed(b"refreshed".to_vec()),
            Some(LATER),
            None,
        )
        .await;
    assert_eq!(
        moved,
        Ok(true),
        "connection_repo/{CASE}: swap_sealed at the current version failed"
    );
    check(before, 10, vec![c.clone(), a.clone()]).await;

    repo.set_status(&erin, &c.1, Status::NeedsReauth)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{CASE}: set_status failed: {e}"));
    check(before, 10, vec![a.clone()]).await;
    repo.delete(&erin, &a.1)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{CASE}: delete failed: {e}"));
    check(before, 10, vec![]).await;
    repo.set_status(&erin, &d.1, Status::Active)
        .await
        .unwrap_or_else(|e| panic!("connection_repo/{CASE}: set_status failed: {e}"));
    check(before, 10, vec![d]).await;
}
