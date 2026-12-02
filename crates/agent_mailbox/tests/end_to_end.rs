//! Two agent teammates mail each other through the real routes, service,
//! Postgres storage and deadsimple adapter, against the fake vendor served on
//! a local port; mail arrives from outside, and removal deletes a mailbox.

use std::sync::Arc;

use agent_mailbox::domain::models::{MailCall, VendorMode};
use agent_mailbox::domain::ports::MailUsage;
use agent_mailbox::domain::ports::TeammatesRollout;
use agent_mailbox::domain::service::AgentMailboxService;
use agent_mailbox::inbound::axum_router::{
    AgentMailboxRouterState, agent_mailbox_router, internal_agent_mailbox_router,
};
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};
use agent_mailbox::outbound::pg::{PgAgentDirectory, PgAgentMailboxRepository};
use agent_mailbox_fake_vendor::FakeVendor;
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use macro_authorization::{
    InternalIdentityClaims, MacroAuthorizationError, MacroAuthorizationService,
    MacroAuthorizationState,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use model_user::UserContext;
use rootcause::Report;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const ADA: &str = "macro|ada-e2e@agents.macro.invalid";
const BEN: &str = "macro|ben-e2e@agents.macro.invalid";
const VENDOR_KEY: &str = "dse_fake_not_live";
const INTERNAL_KEY: &str = "internal-key";

/// Each agent's bearer token is its own account id.
#[derive(Clone)]
struct BearerIsTheAgent;

impl MacroAuthorizationService for BearerIsTheAgent {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt != ADA && jwt != BEN {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(UserContext {
            user_id: jwt.to_owned(),
            fusion_user_id: String::new(),
            organization_id: None,
            permissions: None,
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<macro_authorization::ValidatedCredential, Report<MacroAuthorizationError>> {
        let mut credential =
            macro_authorization::ValidatedCredential::session(self.authorize(jwt).await?);
        credential.origin = macro_authorization::CredentialOrigin::MacroApiJwt;
        Ok(credential)
    }

    async fn authorize_internal(
        &self,
        key: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if key == INTERNAL_KEY {
            return Ok(None);
        }
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

async fn insert_agent(pool: &PgPool, id: &str, name: &str) {
    let macro_user_id = Uuid::now_v7();
    let email = id.trim_start_matches("macro|");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
        macro_user_id,
        email,
        format!("cus_{email}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, name, macro_user_id, "isAgent") VALUES ($1, $2, $3, $4, TRUE)"#,
        id,
        email,
        name,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    let team_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', $2)",
        team_id,
        id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES ($1, $2, '{}')",
        id,
        team_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// Agent teammates on for every agent (the rollout's own tests are in
/// `agent_credentials`).
struct RolloutOn;

impl TeammatesRollout for RolloutOn {
    async fn enabled(&self, _agent: &macro_user_id::user_id::MacroUserIdStr<'_>) -> bool {
        true
    }
}

/// Bills nothing it checks: the service's billing is tested in its unit
/// tests and the ledger's in `usage_ledger`.
struct Billed;

impl MailUsage for Billed {
    fn record<'a>(
        &'a self,
        _agent: &'a MacroUserIdStr<'_>,
        _call: MailCall,
        _key: String,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<(), Report>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

struct Stack {
    agent_routes: Router,
    internal_routes: Router,
    vendor: String,
}

async fn stack(pool: PgPool) -> Stack {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let vendor = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(axum::serve(listener, FakeVendor::new(VENDOR_KEY).router()).into_future());

    let service = AgentMailboxService::new(
        PgAgentMailboxRepository::new(pool.clone()),
        DeadSimple::new(&vendor, ApiKey::new(VENDOR_KEY.to_owned())).unwrap(),
        PgAgentDirectory::new(pool),
        RolloutOn,
        VendorMode::Fake,
        Arc::new(Billed),
    );
    let state = AgentMailboxRouterState {
        service: Arc::new(service),
        authorization_state: MacroAuthorizationState::new(Arc::new(BearerIsTheAgent)),
    };
    Stack {
        agent_routes: agent_mailbox_router(state.clone()),
        internal_routes: internal_agent_mailbox_router(state),
        vendor,
    }
}

async fn call(
    router: &Router,
    agent: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {agent}"));
    let body = if body.is_null() {
        Body::empty()
    } else {
        request = request.header(header::CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    };
    let response = router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_teammates_send_receive_and_reply_and_removal_deletes_the_mailbox(pool: PgPool) {
    insert_agent(&pool, ADA, "Ada").await;
    insert_agent(&pool, BEN, "Ben").await;
    let stack = stack(pool).await;
    let routes = &stack.agent_routes;

    // Each teammate's mailbox is made on first use, named after it.
    let (status, ada) = call(routes, ADA, "GET", "/", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ada["address"], "ada@fake-vendor.invalid");
    assert_eq!(ada["notice"], "fake vendor, not live");
    let (_, ben) = call(routes, BEN, "GET", "/", Value::Null).await;
    assert_eq!(ben["address"], "ben@fake-vendor.invalid");

    // Ada sends to Ben; a retry with the same key sends once.
    let send = json!({
        "idempotencyKey": Uuid::from_u128(1),
        "to": ["ben@fake-vendor.invalid"],
        "subject": "Quarterly numbers",
        "textBody": "Can you send me the Q3 sheet?",
    });
    let (status, sent) = call(routes, ADA, "POST", "/messages", send.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, resent) = call(routes, ADA, "POST", "/messages", send).await;
    assert_eq!(resent, sent);

    // Ben receives it, reads it and replies in the thread.
    let (_, page) = call(routes, BEN, "GET", "/messages", Value::Null).await;
    let messages = page["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["from"], "ada@fake-vendor.invalid");
    assert_eq!(messages[0]["direction"], "inbound");
    let received = messages[0]["id"].as_str().unwrap().to_owned();
    let (_, read) = call(
        routes,
        BEN,
        "GET",
        &format!("/messages/{received}"),
        Value::Null,
    )
    .await;
    assert_eq!(read["textBody"], "Can you send me the Q3 sheet?");
    let (status, _) = call(
        routes,
        BEN,
        "POST",
        &format!("/messages/{received}/reply"),
        json!({"idempotencyKey": Uuid::from_u128(2), "textBody": "Attached, see the link."}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // Ada sees the reply in the same thread; Ben's message ids are not hers.
    let (_, page) = call(routes, ADA, "GET", "/messages", Value::Null).await;
    let reply = page["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["direction"] == "inbound")
        .unwrap()
        .clone();
    assert_eq!(reply["subject"], "Re: Quarterly numbers");
    assert_eq!(reply["threadId"], sent["threadId"]);
    let (status, _) = call(
        routes,
        ADA,
        "GET",
        &format!("/messages/{received}"),
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Mail from outside lands in Ada's mailbox.
    let delivered = reqwest::Client::new()
        .post(format!("{}/fake/deliver", stack.vendor))
        .bearer_auth(VENDOR_KEY)
        .json(&json!({
            "from": "customer@example.com",
            "to": "ada@fake-vendor.invalid",
            "subject": "Order 1142",
            "text_body": "Where is my order?",
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(delivered.status(), reqwest::StatusCode::ACCEPTED);
    let (_, page) = call(routes, ADA, "GET", "/messages", Value::Null).await;
    assert!(
        page["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|message| message["from"] == "customer@example.com")
    );

    // Removing Ben deletes his mailbox and its mail; asking again makes a new one.
    let release = Request::delete(format!("/user/{}", urlencoding::encode(BEN)))
        .header(macro_authorization::INTERNAL_API_KEY_HEADER, INTERNAL_KEY)
        .body(Body::empty())
        .unwrap();
    let released = stack
        .internal_routes
        .clone()
        .oneshot(release)
        .await
        .unwrap();
    assert_eq!(released.status(), StatusCode::NO_CONTENT);
    let (status, ben_again) = call(routes, BEN, "GET", "/", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ben_again["address"], "ben@fake-vendor.invalid");
    let (_, page) = call(routes, BEN, "GET", "/messages", Value::Null).await;
    assert_eq!(page["messages"], json!([]));
}
