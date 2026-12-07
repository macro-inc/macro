use std::collections::{BTreeMap, BTreeSet};

use chrono::{TimeZone, Utc};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, Connection, ConnectionId, Credential, MacroUserId,
    OAuthClient, ProviderId, ProviderSecrets, Secret, Status, StoredConnection,
};
use connector_core::ports::outbound::{ConnectionRepo, Vault};
use macro_kms::FakeKms;
use url::Url;

use super::{Options, Outcome, Report, client_partition, connection_id, migrate};
use crate::fixtures::{
    MACRO, MemOldStore, OTHER_CUSTOMER, Store, dcr_client, grant_json, id, row, seal_old_with_aad,
    with_client, with_grant,
};
use crate::old::OldConnection;
use crate::old_seal::OldSeal;

const GOOGLE: &str = "https://accounts.google.com";
const GMAIL: &str = "google-mail-mcp";
const GMAIL_CURRENT: &str = "gmail-agent.apps.googleusercontent.com";
const GMAIL_RETIRED: &str = "gmail-old.apps.googleusercontent.com";
const SUPABASE: &str = "https://api.supabase.com";
const PAYPAL: &str = "https://mcp.paypal.com";
const CLOUDFLARE: &str = "https://mcp.cloudflare.com";
const CALLBACK: &str = "https://connect.macro.com/v1/oauth/callback";
const PROD: &str = "https://connect.macro.com";
/// 2027-01-01T00:00:00Z.
const EXPIRES: i64 = 1_798_761_600;

fn opts(apply: bool) -> Options {
    Options {
        customer: MACRO,
        apps: connector_defs::connect_apps().expect("the app map loads"),
        labels: BTreeMap::from([(ProviderId(GMAIL.into()), "Gmail".into())]),
        cimd_origins: vec![Url::parse(PROD).expect("url")],
        client_secret_post_issuers: BTreeSet::from(["https://id.superhuman.com".to_owned()]),
        apply,
    }
}

fn user(name: &str) -> MacroUserId {
    MacroUserId::try_from(format!("macro|{name}@example.com")).expect("user")
}

fn token(access: &str, refresh: Option<&str>) -> Vec<u8> {
    let at = Utc.timestamp_opt(EXPIRES, 0).single();
    grant_json(access, refresh, "Bearer", at, &["read"])
}

fn client(id: &str, secret: Option<&str>, auth: ClientAuth) -> OAuthClient {
    OAuthClient {
        id: ClientId(id.into()),
        secret: secret.map(|s| Secret(s.into())),
        auth,
    }
}

/// A store whose Gmail secrets hold the current and one retired client.
fn store() -> Store {
    let store = Store::new();
    store.secrets.put(
        ProviderId(GMAIL.into()),
        ProviderSecrets {
            clients: Some(ClientSet {
                current: client(GMAIL_CURRENT, Some("s1"), ClientAuth::Basic),
                retired: vec![client(GMAIL_RETIRED, Some("s0"), ClientAuth::Basic)],
            }),
            keys: BTreeMap::new(),
        },
    );
    store.secrets.put(
        ProviderId("notion".into()),
        ProviderSecrets {
            clients: Some(ClientSet {
                current: client("notion-own", Some("ns"), ClientAuth::Basic),
                retired: Vec::new(),
            }),
            keys: BTreeMap::new(),
        },
    );
    store
}

async fn gmail(kms: &FakeKms, n: u128, who: &str, client_id: &str) -> OldConnection {
    let r = with_client(row(n, who, "gmail"), "own_app", GOOGLE, client_id);
    with_grant(
        kms,
        r,
        &token(&format!("access-{n}"), Some(&format!("refresh-{n}"))),
        None,
    )
    .await
}

async fn run(kms: FakeKms, old: &MemOldStore, store: &Store, opts: &Options) -> Report {
    migrate(old, &OldSeal::new(kms), &store.ports(), opts)
        .await
        .expect("the run completes")
}

fn outcome(report: &Report, n: u128) -> Outcome {
    report
        .rows
        .iter()
        .find(|r| r.old_connection == id(n))
        .map(|r| r.outcome)
        .expect("a report row")
}

fn stored(store: &Store, n: u128) -> StoredConnection {
    let want = connection_id(id(n));
    store
        .connections
        .rows()
        .into_iter()
        .find(|r| r.connection.id == want)
        .expect("stored under the derived id")
}

async fn opened(store: &Store, row: &StoredConnection) -> Credential {
    store
        .vault
        .open(&row.connection.user, &row.connection.id, &row.sealed)
        .await
        .expect("the new seal opens")
}

#[tokio::test]
async fn own_app_grant_on_the_current_client_migrates() {
    let kms = FakeKms::new();
    let old = MemOldStore {
        connections: vec![gmail(&kms, 1, "ada", GMAIL_CURRENT).await],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Migrated);
    assert_eq!(report.cimd_partition, None);

    let row = stored(&store, 1);
    let old_row = &old.connections[0];
    assert_eq!(row.connection.user, user("ada"));
    assert_eq!(row.connection.provider, ProviderId(GMAIL.into()));
    assert_eq!(row.connection.status, Status::Active);
    assert_eq!(
        Some(&row.connection.account.id.0),
        old_row.vendor_account.as_ref()
    );
    assert_eq!(row.connection.account.label, "Gmail");
    assert_eq!(row.client, Some(ClientId(GMAIL_CURRENT.into())));
    assert_eq!(row.expires_at, Some(EXPIRES as u64));
    assert!(row.config.0.is_empty(), "own clients need no config");
    match opened(&store, &row).await {
        Credential::Token {
            access,
            refresh,
            expires_at,
        } => {
            assert_eq!(access.0, "access-1");
            assert_eq!(refresh.map(|r| r.0).as_deref(), Some("refresh-1"));
            assert_eq!(expires_at, Some(EXPIRES as u64));
        }
        other => panic!("expected a token, got {other:?}"),
    }
}

#[tokio::test]
async fn own_app_grant_on_a_retired_client_keeps_that_client() {
    let kms = FakeKms::new();
    let old = MemOldStore {
        connections: vec![gmail(&kms, 1, "ada", GMAIL_RETIRED).await],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Migrated);
    assert_eq!(
        stored(&store, 1).client,
        Some(ClientId(GMAIL_RETIRED.into()))
    );
}

#[tokio::test]
async fn a_client_the_new_service_cant_name_is_refused() {
    let kms = FakeKms::new();
    let mut no_secrets = with_client(
        row(3, "cy", "github"),
        "own_app",
        "https://github.com",
        "gh",
    );
    no_secrets = with_grant(&kms, no_secrets, &token("a3", None), None).await;
    let old = MemOldStore {
        connections: vec![gmail(&kms, 1, "ada", "some-other-client").await, no_secrets],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::UnknownClient);
    assert_eq!(
        outcome(&report, 3),
        Outcome::UnknownClient,
        "no provider secrets"
    );
    assert!(store.connections.rows().is_empty());
    assert_eq!(report.refused(), 2);
}

#[tokio::test]
async fn dcr_registrations_are_carried_current_and_replaced() {
    let kms = FakeKms::new();
    let supa = |n, who, client_id| {
        let r = with_client(row(n, who, "supabase"), "dcr", SUPABASE, client_id);
        let kms = &kms;
        async move { with_grant(kms, r, &token("a", Some("r")), None).await }
    };
    let coda = with_client(
        row(3, "cy", "coda"),
        "dcr",
        "https://id.superhuman.com",
        "coda-1",
    );
    let old = MemOldStore {
        connections: vec![
            supa(1, "ada", "sb-old").await,
            supa(2, "bo", "sb-new").await,
            with_grant(&kms, coda, &token("a", Some("r")), None).await,
        ],
        dcr: vec![
            dcr_client(&kms, SUPABASE, CALLBACK, "sb-old", Some("old-secret"), true).await,
            dcr_client(
                &kms,
                SUPABASE,
                CALLBACK,
                "sb-new",
                Some("new-secret"),
                false,
            )
            .await,
            dcr_client(&kms, SUPABASE, CALLBACK, "sb-unused", Some("x"), true).await,
            dcr_client(
                &kms,
                "https://id.superhuman.com",
                CALLBACK,
                "coda-1",
                Some("c"),
                false,
            )
            .await,
        ],
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(report.refused(), 0, "{report:?}");
    assert_eq!(report.clients_carried, 3);

    let issuer = Url::parse(SUPABASE).expect("url");
    let mut held = store.clients.all(&issuer);
    held.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    let summary: Vec<_> = held
        .iter()
        .map(|(c, cur)| {
            (
                c.id.0.as_str(),
                c.secret.as_ref().map(|s| s.0.as_str()),
                c.auth,
                *cur,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("sb-new", Some("new-secret"), ClientAuth::Basic, true),
            ("sb-old", Some("old-secret"), ClientAuth::Basic, false),
        ],
        "only the clients grants use, Connect's current one current"
    );
    let coda = store
        .clients
        .all(&Url::parse("https://id.superhuman.com").expect("url"));
    assert_eq!(
        coda[0].0.auth,
        ClientAuth::Post,
        "a client_secret_post issuer"
    );

    let row = stored(&store, 1);
    assert_eq!(row.client, Some(ClientId("sb-old".into())));
    assert_eq!(
        row.config.0.get("issuer").map(String::as_str),
        Some(SUPABASE)
    );
    assert_eq!(
        row.config.0.get("server_url").map(String::as_str),
        Some("https://mcp.supabase.com/mcp")
    );
    assert_eq!(
        row.config.0.get("resource").map(String::as_str),
        Some("https://mcp.supabase.com/mcp")
    );
}

#[tokio::test]
async fn a_per_customer_dcr_client_never_becomes_current() {
    let kms = FakeKms::new();
    let partition_callback = format!("{CALLBACK}/{}", client_partition(MACRO));
    let r = with_client(row(1, "ada", "paypal"), "dcr", PAYPAL, "pp-1");
    let old = MemOldStore {
        connections: vec![with_grant(&kms, r, &token("a", Some("r")), None).await],
        dcr: vec![dcr_client(&kms, PAYPAL, &partition_callback, "pp-1", None, false).await],
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Migrated);
    let held = store.clients.all(&Url::parse(PAYPAL).expect("url"));
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].0.auth, ClientAuth::None, "a public client");
    assert!(
        !held[0].1,
        "new consents use the shared callback, not this client"
    );
}

#[tokio::test]
async fn a_dcr_grant_without_its_registration_is_refused() {
    let kms = FakeKms::new();
    let r = with_client(row(1, "ada", "supabase"), "dcr", SUPABASE, "gone");
    let old = MemOldStore {
        connections: vec![with_grant(&kms, r, &token("a", Some("r")), None).await],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::UnknownClient);
}

#[tokio::test]
async fn a_partitioned_cimd_client_id_is_recorded_exactly() {
    let kms = FakeKms::new();
    let doc = format!(
        "{PROD}/v1/oauth/clients/{}/client-metadata.json",
        client_partition(MACRO)
    );
    let other = format!(
        "{PROD}/v1/oauth/clients/{}/client-metadata.json",
        client_partition(OTHER_CUSTOMER)
    );
    let elsewhere = format!(
        "https://connect.example.com/v1/oauth/clients/{}/client-metadata.json",
        client_partition(MACRO)
    );
    let cf = |n, who, client_id: &str| {
        let r = with_client(row(n, who, "cloudflare"), "cimd", CLOUDFLARE, client_id);
        let kms = &kms;
        async move { with_grant(kms, r, &token("a", Some("r")), None).await }
    };
    let old = MemOldStore {
        connections: vec![
            cf(1, "ada", &doc).await,
            cf(2, "bo", &other).await,
            cf(3, "cy", &elsewhere).await,
            cf(4, "di", &format!("{PROD}/v1/oauth/client-metadata.json")).await,
        ],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Migrated);
    assert_eq!(
        outcome(&report, 2),
        Outcome::UnknownClient,
        "another customer's partition"
    );
    assert_eq!(
        outcome(&report, 3),
        Outcome::UnknownClient,
        "an origin not served"
    );
    assert_eq!(
        outcome(&report, 4),
        Outcome::UnknownClient,
        "the app used partitions"
    );
    let row = stored(&store, 1);
    assert_eq!(row.client, Some(ClientId(doc)));
    assert_eq!(
        row.config.0.get("issuer").map(String::as_str),
        Some(CLOUDFLARE)
    );
    assert!(
        store
            .clients
            .all(&Url::parse(CLOUDFLARE).expect("url"))
            .is_empty()
    );
}

#[tokio::test]
async fn an_api_key_row_becomes_a_key_connection() {
    let kms = FakeKms::new();
    let mut r = row(1, "ada", "granola:api");
    r.oauth_issuer = Some("connect:api_key".into());
    r.scopes = Vec::new();
    let key = grant_json("granola-key", None, "api_key", None, &[]);
    let old = MemOldStore {
        connections: vec![with_grant(&kms, r, &key, None).await],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Migrated);
    let row = stored(&store, 1);
    assert_eq!(row.connection.provider, ProviderId("granola".into()));
    assert_eq!(row.client, None);
    assert_eq!(row.expires_at, None);
    match opened(&store, &row).await {
        Credential::Key(k) => assert_eq!(k.0, "granola-key"),
        other => panic!("expected a key, got {other:?}"),
    }
}

#[tokio::test]
async fn a_token_where_a_key_belongs_and_the_reverse_are_refused() {
    let kms = FakeKms::new();
    let key_row = row(1, "ada", "granola:api");
    let gmail_key = with_client(row(2, "bo", "gmail"), "own_app", GOOGLE, GMAIL_CURRENT);
    let old = MemOldStore {
        connections: vec![
            with_grant(&kms, key_row, &token("t", None), None).await,
            with_grant(
                &kms,
                gmail_key,
                &grant_json("k", None, "api_key", None, &[]),
                None,
            )
            .await,
        ],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::UnexpectedTokenType);
    assert_eq!(outcome(&report, 2), Outcome::UnexpectedTokenType);
}

#[tokio::test]
async fn an_api_row_is_its_own_connection() {
    let kms = FakeKms::new();
    let mcp = with_client(
        row(1, "ada", "notion"),
        "cimd",
        "https://mcp.notion.com",
        &format!("{PROD}/v1/oauth/client-metadata.json"),
    );
    let api = with_client(
        row(2, "ada", "notion:api"),
        "own_app",
        "connect:api",
        "notion-own",
    );
    let old = MemOldStore {
        connections: vec![
            with_grant(&kms, mcp, &token("mcp", Some("r")), None).await,
            with_grant(&kms, api, &token("rest", None), None).await,
        ],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(report.refused(), 0, "{report:?}");
    let listed: Vec<Connection> = store.connections.list(&user("ada")).await.expect("list");
    let mut providers: Vec<_> = listed.iter().map(|c| c.provider.0.as_str()).collect();
    providers.sort_unstable();
    assert_eq!(providers, ["notion", "notion-mcp"]);
    assert_ne!(
        stored(&store, 1).connection.id,
        stored(&store, 2).connection.id
    );
    assert_eq!(
        stored(&store, 2).client,
        Some(ClientId("notion-own".into()))
    );
}

#[tokio::test]
async fn datadog_rows_map_by_their_site() {
    let kms = FakeKms::new();
    let dd = |n, who, tenant: Option<&str>, issuer: &str| {
        let mut r = with_client(row(n, who, "datadog"), "dcr", issuer, "dd-client");
        r.tenant = tenant.map(str::to_owned);
        let kms = &kms;
        async move { with_grant(kms, r, &token("a", Some("r")), None).await }
    };
    let us1 = "https://mcp.datadoghq.com";
    let us5 = "https://mcp.us5.datadoghq.com";
    let old = MemOldStore {
        connections: vec![
            dd(1, "ada", Some("us5.datadoghq.com"), us5).await,
            dd(2, "bo", None, us1).await,
        ],
        dcr: vec![
            dcr_client(&kms, us5, CALLBACK, "dd-client", None, false).await,
            dcr_client(&kms, us1, CALLBACK, "dd-client", None, false).await,
        ],
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(report.refused(), 0, "{report:?}");
    assert_eq!(stored(&store, 1).connection.provider.0, "datadog-us5-mcp");
    assert_eq!(
        stored(&store, 1)
            .config
            .0
            .get("server_url")
            .map(String::as_str),
        Some("https://mcp.us5.datadoghq.com/v1/mcp")
    );
    assert_eq!(stored(&store, 2).connection.provider.0, "datadog-mcp");
}

#[tokio::test]
async fn zendesk_fills_its_subdomain_and_server_from_the_tenant() {
    let kms = FakeKms::new();
    let doc = format!("{PROD}/v1/oauth/client-metadata.json");
    let mut with = with_client(
        row(1, "ada", "zendesk"),
        "cimd",
        "https://acme.zendesk.com",
        &doc,
    );
    with.tenant = Some("acme".into());
    let without = with_client(
        row(2, "bo", "zendesk"),
        "cimd",
        "https://x.zendesk.com",
        &doc,
    );
    let old = MemOldStore {
        connections: vec![
            with_grant(&kms, with, &token("a", Some("r")), None).await,
            with_grant(&kms, without, &token("a", Some("r")), None).await,
        ],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Migrated);
    assert_eq!(outcome(&report, 2), Outcome::MissingTenant);
    let config = stored(&store, 1).config.0;
    assert_eq!(config.get("subdomain").map(String::as_str), Some("acme"));
    assert_eq!(
        config.get("server_url").map(String::as_str),
        Some("https://acme.zendesk.com/mcp")
    );
}

#[tokio::test]
async fn undecryptable_rows_are_refused() {
    let kms = FakeKms::new();
    let mut tampered = gmail(&kms, 1, "ada", GMAIL_CURRENT).await;
    if let Some(g) = tampered.grant.as_mut() {
        g.envelope.ciphertext[3] ^= 0x40;
    }
    let mut wrong_aad = with_client(row(2, "bo", "gmail"), "own_app", GOOGLE, GMAIL_CURRENT);
    let aad = format!("connect-grant-v1:{MACRO}:{}", id(9));
    let envelope = seal_old_with_aad(&kms, MACRO, id(2), &aad, &token("a", None)).await;
    wrong_aad.grant = Some(crate::old::OldGrant {
        envelope,
        access_token_expires_at: None,
        refresh_by: None,
    });
    let no_grant = with_client(row(3, "cy", "gmail"), "own_app", GOOGLE, GMAIL_CURRENT);
    let old = MemOldStore {
        connections: vec![tampered, wrong_aad, no_grant],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::Undecryptable);
    assert_eq!(outcome(&report, 2), Outcome::Undecryptable);
    assert_eq!(outcome(&report, 3), Outcome::NoGrant);
    assert!(store.connections.rows().is_empty());
}

#[tokio::test]
async fn unknown_apps_users_and_kinds_are_refused() {
    let kms = FakeKms::new();
    let unknown_app = with_client(row(1, "ada", "nope"), "own_app", GOOGLE, GMAIL_CURRENT);
    let mut bad_user = gmail(&kms, 2, "bo", GMAIL_CURRENT).await;
    bad_user.external_user_id = "not-a-macro-user".into();
    let customer_app = with_client(row(3, "cy", "gmail"), "customer_app", GOOGLE, GMAIL_CURRENT);
    let mismatch = with_client(row(4, "di", "gmail"), "dcr", GOOGLE, GMAIL_CURRENT);
    let mut bad_status = gmail(&kms, 5, "ed", GMAIL_CURRENT).await;
    bad_status.status = "deleted".into();
    let old = MemOldStore {
        connections: vec![
            with_grant(&kms, unknown_app, &token("a", None), None).await,
            bad_user,
            with_grant(&kms, customer_app, &token("a", None), None).await,
            with_grant(&kms, mismatch, &token("a", None), None).await,
            bad_status,
        ],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::UnknownApp);
    assert_eq!(outcome(&report, 2), Outcome::BadUser);
    assert_eq!(outcome(&report, 3), Outcome::CustomerAppClient);
    assert_eq!(outcome(&report, 4), Outcome::ClientKindMismatch);
    assert_eq!(outcome(&report, 5), Outcome::BadStatus);
    assert!(store.connections.rows().is_empty());
}

#[tokio::test]
async fn other_customers_rows_are_not_read() {
    let kms = FakeKms::new();
    let mut theirs = gmail(&kms, 1, "ada", GMAIL_CURRENT).await;
    theirs.customer_id = OTHER_CUSTOMER;
    let old = MemOldStore {
        connections: vec![theirs],
        dcr: Vec::new(),
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(true)).await;
    assert!(report.rows.is_empty());
}

#[tokio::test]
async fn needs_reauth_carries_over_and_refresh_by_pulls_the_expiry_forward() {
    let kms = FakeKms::new();
    let mut r = with_client(row(1, "ada", "gmail"), "own_app", GOOGLE, GMAIL_CURRENT);
    r.status = "needs_reauth".into();
    let keep_alive = Utc.timestamp_opt(EXPIRES - 3_600, 0).single();
    let old = MemOldStore {
        connections: vec![with_grant(&kms, r, &token("a", Some("r")), keep_alive).await],
        dcr: Vec::new(),
    };
    let store = store();
    run(kms, &old, &store, &opts(true)).await;
    let row = stored(&store, 1);
    assert_eq!(row.connection.status, Status::NeedsReauth);
    assert_eq!(row.expires_at, Some((EXPIRES - 3_600) as u64));
    assert_eq!(row.connection.account.label, "Gmail");
}

#[tokio::test]
async fn a_rerun_changes_nothing_and_never_overwrites_a_refreshed_grant() {
    let kms = std::sync::Arc::new(FakeKms::new());
    let old = MemOldStore {
        connections: vec![gmail(&kms, 1, "ada", GMAIL_CURRENT).await],
        dcr: Vec::new(),
    };
    let store = store();
    let seal = OldSeal::new(kms.clone());
    let first = migrate(&old, &seal, &store.ports(), &opts(true))
        .await
        .expect("run");
    assert_eq!(outcome(&first, 1), Outcome::Migrated);

    // The new service refreshes it.
    let row = stored(&store, 1);
    let fresh = Credential::Token {
        access: Secret("refreshed".into()),
        refresh: Some(Secret("rotated".into())),
        expires_at: Some(EXPIRES as u64 + 3_600),
    };
    let sealed = store
        .vault
        .seal(&row.connection.user, &row.connection.id, &fresh)
        .await
        .expect("seal");
    assert!(
        store
            .connections
            .swap_sealed(
                &row.connection.user,
                &row.connection.id,
                row.version,
                sealed,
                fresh.expires_at(),
                None,
            )
            .await
            .expect("swap")
    );

    let second = migrate(&old, &seal, &store.ports(), &opts(true))
        .await
        .expect("rerun");
    assert_eq!(outcome(&second, 1), Outcome::AlreadyMigrated);
    assert_eq!(store.connections.rows().len(), 1);
    match opened(&store, &stored(&store, 1)).await {
        Credential::Token { access, .. } => assert_eq!(access.0, "refreshed"),
        other => panic!("expected a token, got {other:?}"),
    }
}

#[tokio::test]
async fn an_account_the_user_connected_again_in_the_new_service_wins() {
    let kms = FakeKms::new();
    let old_row = gmail(&kms, 1, "ada", GMAIL_RETIRED).await;
    let store = store();
    // Ada connected the same account in the new service first.
    let mut theirs = StoredConnection {
        connection: Connection {
            id: ConnectionId("conn-new".into()),
            user: user("ada"),
            provider: ProviderId(GMAIL.into()),
            account: connector_core::model::Account {
                id: connector_core::model::AccountId(
                    old_row.vendor_account.clone().expect("vendor account"),
                ),
                label: "ada".into(),
            },
            scopes: Vec::new(),
            status: Status::Active,
        },
        config: Default::default(),
        sealed: connector_core::model::Sealed(b"theirs".to_vec()),
        client: Some(ClientId(GMAIL_CURRENT.into())),
        expires_at: None,
        issued_at: None,
        version: 1,
    };
    theirs = store.connections.upsert(theirs).await.expect("upsert");
    let old = MemOldStore {
        connections: vec![old_row],
        dcr: Vec::new(),
    };
    let report = run(kms, &old, &store, &opts(true)).await;
    assert_eq!(outcome(&report, 1), Outcome::AccountTaken);
    let rows = store.connections.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].connection.id, theirs.connection.id);
    assert_eq!(rows[0].sealed.0, b"theirs");
}

#[tokio::test]
async fn a_dry_run_writes_nothing() {
    let kms = FakeKms::new();
    let supa = with_client(row(2, "bo", "supabase"), "dcr", SUPABASE, "sb-new");
    let old = MemOldStore {
        connections: vec![
            gmail(&kms, 1, "ada", GMAIL_CURRENT).await,
            with_grant(&kms, supa, &token("a", Some("r")), None).await,
            gmail(&kms, 3, "cy", "unknown").await,
        ],
        dcr: vec![dcr_client(&kms, SUPABASE, CALLBACK, "sb-new", Some("s"), false).await],
    };
    let store = store();
    let report = run(kms, &old, &store, &opts(false)).await;
    assert_eq!(outcome(&report, 1), Outcome::WouldMigrate);
    assert_eq!(outcome(&report, 2), Outcome::WouldMigrate);
    assert_eq!(outcome(&report, 3), Outcome::UnknownClient);
    assert_eq!(report.clients_carried, 1);
    assert!(store.connections.rows().is_empty());
    assert!(
        store
            .clients
            .all(&Url::parse(SUPABASE).expect("url"))
            .is_empty()
    );
    let counts = report.counts();
    assert_eq!(
        counts.get(&("gmail".into(), Outcome::WouldMigrate)),
        Some(&1)
    );
    assert_eq!(
        counts.get(&("gmail".into(), Outcome::UnknownClient)),
        Some(&1)
    );
}

#[tokio::test]
async fn kms_outage_stops_the_run_instead_of_refusing() {
    let kms = FakeKms::new();
    let old = MemOldStore {
        connections: vec![gmail(&kms, 1, "ada", GMAIL_CURRENT).await],
        dcr: Vec::new(),
    };
    kms.fail_next(macro_kms::KmsError::unavailable());
    let store = store();
    let err = migrate(&old, &OldSeal::new(kms), &store.ports(), &opts(true))
        .await
        .expect_err("stops");
    assert!(matches!(err, super::MigrateError::KmsUnavailable(at) if at == id(1)));
}

#[test]
fn derived_ids_are_stable_and_distinct() {
    assert_eq!(connection_id(id(1)), connection_id(id(1)));
    assert_ne!(connection_id(id(1)), connection_id(id(2)));
    // Pinned: a changed namespace would make re-runs duplicate every row.
    // UUIDv5 of the nil UUID, computed with Python's uuid module.
    assert_eq!(
        connection_id(uuid::Uuid::nil()).0,
        "9269b0b6-9f69-5d65-adfa-86112a15b3ef"
    );
}

/// The client ID a token request authenticated as: Basic, else the form's.
fn token_client(seen: &connector_testkit::vendor::Seen) -> Option<String> {
    use base64::Engine;
    if let Some(basic) = seen
        .headers
        .get(http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
    {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(basic)
            .ok()?;
        let decoded = String::from_utf8(decoded).ok()?;
        return decoded.split_once(':').map(|(id, _)| id.to_owned());
    }
    url::form_urlencoded::parse(&seen.body)
        .find(|(k, _)| k == "client_id")
        .map(|(_, v)| v.into_owned())
}

fn is_refresh(seen: &connector_testkit::vendor::Seen) -> bool {
    url::form_urlencoded::parse(&seen.body).any(|(k, v)| k == "grant_type" && v == "refresh_token")
}

/// A grant Connect issued on a client that is retired now, migrated, then
/// refreshed by the new service against `FakeVendor`: the refresh
/// authenticates as that same client and the call goes through.
#[tokio::test]
async fn the_new_service_refreshes_a_migrated_grant_on_its_own_client() {
    use connector_testkit::world::{InProcess, PROD_ORIGIN};
    use connector_testkit::{World, modes};

    let mut mode = modes::oauth_pkce_rotating();
    mode.profile = mode.profile.retired_clients(1);
    let world = World::new(&InProcess, 11, PROD_ORIGIN, vec![mode.clone()]).await;
    let clients = world.installed[&mode.profile.name]
        .clients
        .clone()
        .expect("an OAuth vendor installs clients");
    let retired = clients.retired.first().expect("a retired client").clone();
    let provider = mode.def.as_ref().expect("a catalog mode").id.clone();

    // Tokens the vendor issued to the retired client, as Connect held them.
    let scratch = World::user("scratch");
    let made = world.legacy_grant(&scratch, &mode, "alice", &retired).await;
    let made = world.stored(&made.id);
    let Credential::Token {
        access,
        refresh,
        expires_at: Some(expires_at),
    } = world
        .vault
        .open(&scratch, &made.connection.id, &made.sealed)
        .await
        .expect("open")
    else {
        panic!("a legacy grant is an expiring token");
    };
    world
        .connections
        .delete(&scratch, &made.connection.id)
        .await
        .expect("delete the scratch row");

    // Connect's row for it.
    let kms = FakeKms::new();
    let expires = Utc
        .timestamp_opt(i64::try_from(expires_at).expect("secs"), 0)
        .single();
    let plaintext = grant_json(
        &access.0,
        refresh.as_ref().map(|r| r.0.as_str()),
        "Bearer",
        expires,
        &["read"],
    );
    let r = with_client(
        row(1, "ada", "legacy_app"),
        "own_app",
        "https://vendor",
        &retired.id.0,
    );
    let old = MemOldStore {
        connections: vec![with_grant(&kms, r, &plaintext, None).await],
        dcr: Vec::new(),
    };
    let mut options = opts(true);
    options.apps = vec![connector_defs::ConnectApp {
        app_id: "legacy_app".into(),
        tenant: None,
        provider,
        client: connector_defs::ConnectClient::Own,
        client_auth: None,
        tenant_config: None,
        api_key_provider: None,
        partition: None,
        mcp_url: None,
    }];
    let registry = std::sync::Arc::new(crate::fixtures::TestRegistry::default());
    let ports = super::Ports {
        vault: world.vault.clone(),
        connections: world.connections.clone(),
        secrets: world.secrets.clone(),
        clients: registry.clone(),
        client_import: registry,
    };
    let report = migrate(&old, &OldSeal::new(kms), &ports, &options)
        .await
        .expect("migrate");
    assert_eq!(outcome(&report, 1), Outcome::Migrated, "{report:?}");

    // Past expiry, a call makes the new service refresh it.
    let ada = World::user("ada");
    let conn = connection_id(id(1));
    world.clock.set(expires_at + 1);
    let sent = world.vendor.requests().len();
    let reply = world.call_api(&ada, &conn, &mode).await.expect("call");
    assert_eq!(reply.status, 200);
    let stats = world.vendor.stats(&mode.profile.name);
    assert_eq!((stats.refreshes, stats.refused_refreshes), (1, 0));
    let refreshes: Vec<_> = world.vendor.requests()[sent..]
        .iter()
        .filter(|s| is_refresh(s))
        .cloned()
        .collect();
    assert_eq!(refreshes.len(), 1);
    assert_eq!(
        token_client(&refreshes[0]).as_deref(),
        Some(retired.id.0.as_str()),
        "the refresh authenticates as the client that issued the grant"
    );
    assert_eq!(world.stored(&conn).client, Some(retired.id.clone()));
    world.assert_no_canary_leaked();
}
