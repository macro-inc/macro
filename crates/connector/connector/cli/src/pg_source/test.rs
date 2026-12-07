#![expect(
    clippy::disallowed_methods,
    reason = "the test writes Connect's rows with runtime queries"
)]

//! End to end on a real Postgres: Connect's rows in their own schema, read by
//! `PgOldStore` on a read-only connection, migrated into the connector's
//! tables through `PgConnectionRepo` and `PgClientRegistry`.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{TimeZone, Utc};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, Credential, OAuthClient, ProviderId, ProviderSecrets, Secret,
    Status,
};
use connector_core::ports::outbound::{ClientRegistry, ConnectionRepo, Vault};
use connector_outbound::postgres::{PgClientRegistry, PgConnectionRepo};
use connector_outbound::seal::{AesSealer, SealerKeys};
use connector_testkit::adapters::{FakeVault, MemSecrets};
use macro_kms::FakeKms;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Executor, PgPool};
use url::Url;

use super::PgOldStore;
use crate::fixtures::{MACRO, dcr_client, grant_json, id, row, with_client, with_grant};
use crate::migrate::{Options, Outcome, Ports, connection_id, migrate};
use crate::old::{OldConnection, OldDcrClient, OldStore};
use crate::old_seal::OldSeal;

const SCHEMA: &str = include_str!("connect_schema.sql");
const GOOGLE: &str = "https://accounts.google.com";
const SUPABASE: &str = "https://api.supabase.com";
const CALLBACK: &str = "https://connect.macro.com/v1/oauth/callback";
/// 2027-01-01T00:00:00Z.
const EXPIRES: i64 = 1_798_761_600;

async fn insert_connection(pool: &PgPool, c: &OldConnection) {
    sqlx::query(
        "INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes, \
           oauth_issuer, oauth_client_id, oauth_registration_kind, vendor_account) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(c.id)
    .bind(c.customer_id)
    .bind(&c.external_user_id)
    .bind(&c.app_id)
    .bind(&c.status)
    .bind(&c.scopes)
    .bind(&c.oauth_issuer)
    .bind(&c.oauth_client_id)
    .bind(&c.oauth_registration_kind)
    .bind(&c.vendor_account)
    .execute(pool)
    .await
    .expect("insert connection");
    if let Some(tenant) = &c.tenant {
        sqlx::query(
            "INSERT INTO connection_tenants (customer_id, external_user_id, app_id, tenant, mcp_url) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(c.customer_id)
        .bind(&c.external_user_id)
        .bind(&c.app_id)
        .bind(tenant)
        .bind(&c.tenant_mcp_url)
        .execute(pool)
        .await
        .expect("insert tenant");
    }
    if let Some(g) = &c.grant {
        let e = &g.envelope;
        sqlx::query(
            "INSERT INTO grants (connection_id, ciphertext, nonce, encrypted_data_key, kms_key_id, \
               encryption_version, access_token_expires_at, refresh_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(c.id)
        .bind(&e.ciphertext)
        .bind(&e.nonce)
        .bind(&e.encrypted_data_key)
        .bind(&e.kms_key_id)
        .bind(e.encryption_version)
        .bind(g.access_token_expires_at)
        .bind(g.refresh_by)
        .execute(pool)
        .await
        .expect("insert grant");
    }
}

async fn insert_client(pool: &PgPool, c: &OldDcrClient) {
    let e = c.secret.as_ref();
    sqlx::query(
        "INSERT INTO oauth_clients (issuer, redirect_uri, client_id, scopes, replaced_at, \
           secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, \
           secret_encryption_version) \
         VALUES ($1, $2, $3, $4, CASE WHEN $5 THEN now() END, $6, $7, $8, $9, $10)",
    )
    .bind(&c.issuer)
    .bind(&c.redirect_uri)
    .bind(&c.client_id)
    .bind(if c.replaced { "old" } else { "" })
    .bind(c.replaced)
    .bind(e.map(|e| e.ciphertext.clone()))
    .bind(e.map(|e| e.nonce.clone()))
    .bind(e.map(|e| e.encrypted_data_key.clone()))
    .bind(e.map(|e| e.kms_key_id.clone()))
    .bind(e.map(|e| e.encryption_version))
    .execute(pool)
    .await
    .expect("insert client");
}

fn token(access: &str, refresh: Option<&str>) -> Vec<u8> {
    let at = Utc.timestamp_opt(EXPIRES, 0).single();
    grant_json(access, refresh, "Bearer", at, &["read"])
}

fn sealer() -> Arc<AesSealer> {
    let keys = SealerKeys {
        current: 1,
        // base64 of 32 bytes of 0x2a.
        keys: BTreeMap::from([(
            1,
            Secret("KioqKioqKioqKioqKioqKioqKioqKioqKioqKioqKio=".into()),
        )]),
    };
    Arc::new(AesSealer::new(&keys).expect("sealer"))
}

#[sqlx::test(migrations = "../outbound/migrations")]
async fn migrates_from_connects_tables_into_the_connector_tables(
    pool_opts: PgPoolOptions,
    opts: PgConnectOptions,
) {
    // Connect's schema and rows, written on a connection of their own.
    let writer = pool_opts
        .clone()
        .connect_with(opts.clone())
        .await
        .expect("writer");
    writer.execute(SCHEMA).await.expect("Connect's schema");
    let connect = pool_opts
        .clone()
        .connect_with(opts.clone().options([("search_path", "connect")]))
        .await
        .expect("connect pool");
    sqlx::query("INSERT INTO customers (id, name) VALUES ($1, 'Macro')")
        .bind(MACRO)
        .execute(&connect)
        .await
        .expect("customer");

    let kms = Arc::new(FakeKms::new());
    let gmail = with_client(row(1, "ada", "gmail"), "own_app", GOOGLE, "gmail-old");
    let gmail = with_grant(&kms, gmail, &token("g-access", Some("g-refresh")), None).await;
    let mut dd = with_client(
        row(2, "ada", "datadog"),
        "dcr",
        "https://mcp.us5.datadoghq.com",
        "dd",
    );
    dd.tenant = Some("us5.datadoghq.com".into());
    let dd = with_grant(&kms, dd, &token("d", Some("dr")), None).await;
    let supa = with_client(row(3, "bo", "supabase"), "dcr", SUPABASE, "sb-old");
    let supa = with_grant(&kms, supa, &token("s", Some("sr")), None).await;
    let refused = with_client(row(4, "bo", "gmail"), "own_app", GOOGLE, "who-knows");
    let refused = with_grant(&kms, refused, &token("x", None), None).await;
    for c in [&gmail, &dd, &supa, &refused] {
        insert_connection(&connect, c).await;
    }
    for c in [
        dcr_client(
            &kms,
            "https://mcp.us5.datadoghq.com",
            CALLBACK,
            "dd",
            None,
            false,
        )
        .await,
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
    ] {
        insert_client(&connect, &c).await;
    }

    // The job's reader is read-only, as the binary opens it.
    let reader = pool_opts
        .clone()
        .connect_with(opts.clone().options([
            ("search_path", "connect"),
            ("default_transaction_read_only", "on"),
        ]))
        .await
        .expect("reader");
    let source = PgOldStore::new(reader.clone());
    let read = source.connections(MACRO).await.expect("read");
    assert_eq!(read.len(), 4);
    assert_eq!(read[1].tenant.as_deref(), Some("us5.datadoghq.com"));
    assert!(
        sqlx::query("DELETE FROM grants")
            .execute(&reader)
            .await
            .is_err(),
        "the reader can't write"
    );

    let new = pool_opts.connect_with(opts).await.expect("connector pool");
    let registry = Arc::new(PgClientRegistry::new(new.clone(), sealer()));
    let repo = Arc::new(PgConnectionRepo::new(new.clone()));
    let vault = Arc::new(FakeVault::new(3));
    let secrets = Arc::new(MemSecrets::new());
    secrets.put(
        ProviderId("google-mail-mcp".into()),
        ProviderSecrets {
            clients: Some(ClientSet {
                current: OAuthClient {
                    id: ClientId("gmail-agent".into()),
                    secret: Some(Secret("s1".into())),
                    auth: ClientAuth::Basic,
                },
                retired: vec![OAuthClient {
                    id: ClientId("gmail-old".into()),
                    secret: Some(Secret("s0".into())),
                    auth: ClientAuth::Basic,
                }],
            }),
            keys: BTreeMap::new(),
        },
    );
    let ports = Ports {
        vault: vault.clone(),
        connections: repo.clone(),
        secrets,
        clients: registry.clone(),
        client_import: registry.clone(),
    };
    let mut options = Options {
        customer: MACRO,
        apps: connector_defs::connect_apps().expect("apps"),
        labels: BTreeMap::new(),
        cimd_origins: vec![Url::parse("https://connect.macro.com").expect("url")],
        client_secret_post_issuers: Default::default(),
        apply: false,
    };
    let seal = OldSeal::new(kms.clone());

    // Dry run: nothing written.
    let dry = migrate(&source, &seal, &ports, &options)
        .await
        .expect("dry run");
    assert_eq!(dry.totals().get(&Outcome::WouldMigrate), Some(&3));
    assert_eq!(dry.totals().get(&Outcome::UnknownClient), Some(&1));
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM connections")
        .fetch_one(&new)
        .await
        .expect("count");
    assert_eq!(count, 0);

    // Apply.
    options.apply = true;
    let applied = migrate(&source, &seal, &ports, &options)
        .await
        .expect("apply");
    assert_eq!(applied.totals().get(&Outcome::Migrated), Some(&3));
    assert_eq!(applied.clients_carried, 2);

    let ada = gmail_user();
    let stored = repo
        .get(&ada, &connection_id(id(1)))
        .await
        .expect("gmail row");
    assert_eq!(stored.client, Some(ClientId("gmail-old".into())));
    assert_eq!(stored.connection.status, Status::Active);
    match vault
        .open(&ada, &stored.connection.id, &stored.sealed)
        .await
        .expect("opens")
    {
        Credential::Token {
            access, refresh, ..
        } => {
            assert_eq!(access.0, "g-access");
            assert_eq!(refresh.map(|r| r.0).as_deref(), Some("g-refresh"));
        }
        other => panic!("expected a token, got {other:?}"),
    }
    let dd = repo
        .get(&ada, &connection_id(id(2)))
        .await
        .expect("datadog row");
    assert_eq!(dd.connection.provider.0, "datadog-us5-mcp");

    // Supabase: the grant's replaced client is carried and not current; no
    // client is current, since Connect's current one backs no migrated grant.
    let issuer = Url::parse(SUPABASE).expect("url");
    let old = registry
        .get(&issuer, &ClientId("sb-old".into()))
        .await
        .expect("get")
        .expect("carried");
    assert_eq!(old.secret, Some(Secret("old-secret".into())));
    assert_eq!(old.auth, ClientAuth::Basic);
    assert!(registry.current(&issuer).await.expect("current").is_none());
    let us5 = Url::parse("https://mcp.us5.datadoghq.com").expect("url");
    let dd_client = registry
        .current(&us5)
        .await
        .expect("current")
        .expect("dd current");
    assert_eq!(
        (dd_client.id.0.as_str(), dd_client.auth),
        ("dd", ClientAuth::None)
    );

    // Re-run: nothing changes.
    let versions: Vec<i64> = sqlx::query_scalar("SELECT version FROM connections ORDER BY id")
        .fetch_all(&new)
        .await
        .expect("versions");
    let again = migrate(&source, &seal, &ports, &options)
        .await
        .expect("rerun");
    assert_eq!(again.totals().get(&Outcome::AlreadyMigrated), Some(&3));
    assert_eq!(again.clients_carried, 0);
    assert_eq!(
        again.clients_present, 0,
        "already migrated rows need nothing"
    );
    let after: Vec<i64> = sqlx::query_scalar("SELECT version FROM connections ORDER BY id")
        .fetch_all(&new)
        .await
        .expect("versions");
    assert_eq!(versions, after);
}

fn gmail_user() -> connector_core::model::MacroUserId {
    connector_core::model::MacroUserId::try_from("macro|ada@example.com".to_owned()).expect("user")
}
