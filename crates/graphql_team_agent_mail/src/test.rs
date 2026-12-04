use std::sync::{Arc, Mutex};

use agent_mail_realtime::domain::{AgentMailRealtime, MailHint, MailHints};
use async_graphql::{EmptyMutation, EmptySubscription, ID, Object, Schema};
use broadcast::BroadcastSubscription;
use chrono::{TimeZone, Utc};
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt, EntityType};
use futures::StreamExt;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use team_agents::domain::{
    models::TeamAgentError,
    oversight::{
        CostMonth, InjectionRisk, MailPageRequest, TeamAgentCosts, TeamAgentMail,
        TeamAgentMailCursor, TeamAgentMailDirection, TeamAgentMailEntry, TeamAgentMailIndexPage,
        TeamAgentMailPage, TeamAgentMailSendState, TeamAgentMailbox, TeamAgentMailboxSetup,
        TeamAgentOversight,
    },
};
use tokio::sync::Notify;

use crate::{
    GraphqlTeamAgentMailMessage, GraphqlTeamAgentMailbox, TeamAgentMailAuthorizer,
    TeamAgentMailGraphqlContext, TeamAgentMailHints, TeamAgentMailSubscriptionRoot,
    objects::message_key, resolve_team_agent_mail_message, resolve_team_agent_mailbox,
};

const ADMIN: &str = "macro|admin@example.com";
const MEMBER: &str = "macro|member@example.com";
const OTHER_ADMIN: &str = "macro|other-admin@example.com";
const AGENT: &str = "macro|ada-1@agents.macro.invalid";
const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";
const OTHER_TEAM: &str = "0193a1b2-0000-7000-8000-0000000000bb";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// `ADMIN` administers `TEAM`, `OTHER_ADMIN` another team; `MEMBER` is only
/// a member of `TEAM`, so has no admin receipt.
struct Teams;

impl TeamAgentMailAuthorizer for Teams {
    async fn admin_receipt(
        &self,
        viewer: &MacroUserIdStr<'static>,
    ) -> Result<Option<EntityAccessReceipt<AdminTeamRole>>, TeamAgentError> {
        let team = match viewer.as_ref() {
            ADMIN => TEAM,
            OTHER_ADMIN => OTHER_TEAM,
            _ => return Ok(None),
        };
        Ok(Some(
            EntityAccessReceipt::dangerously_assert_authenticated_user(
                viewer.clone(),
                team,
                EntityType::Team,
            ),
        ))
    }
}

fn entry(message_id: &str, text: Option<&str>) -> TeamAgentMailEntry {
    TeamAgentMailEntry {
        message_id: message_id.to_owned(),
        thread_id: None,
        direction: TeamAgentMailDirection::Inbound,
        from: "vendor@example.com".to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec![],
        subject: "Invoice".to_owned(),
        preview: "Attached.".to_owned(),
        text_body: text.map(str::to_owned),
        at: Utc.with_ymd_and_hms(2026, 11, 30, 9, 0, 0).unwrap(),
        injection_risk: InjectionRisk::Low,
        send_state: None,
        send_at: None,
    }
}

fn queued() -> TeamAgentMailEntry {
    TeamAgentMailEntry {
        direction: TeamAgentMailDirection::Outbound,
        send_state: Some(TeamAgentMailSendState::Queued),
        send_at: Some(Utc.with_ymd_and_hms(2026, 11, 30, 11, 0, 0).unwrap()),
        ..entry("queued-k1", None)
    }
}

/// Ada's mailbox on `TEAM`; any other team's receipt reads nothing, as
/// `AgentOversight` answers. Every read is recorded.
#[derive(Default)]
struct Oversight {
    reads: Mutex<Vec<String>>,
}

impl Oversight {
    fn admit(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        read: String,
    ) -> Result<(), TeamAgentError> {
        if receipt.entity().entity_id != TEAM {
            return Err(TeamAgentError::NotFound);
        }
        self.reads.lock().unwrap().push(read);
        Ok(())
    }
}

impl TeamAgentOversight for Oversight {
    async fn mailbox(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentMailbox, TeamAgentError> {
        self.admit(&receipt, "mailbox".to_owned())?;
        Ok(TeamAgentMailbox {
            address: Some("ada@example.net".to_owned()),
            notice: None,
            setup: TeamAgentMailboxSetup::Ready,
        })
    }
    async fn mail(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: MailPageRequest,
    ) -> Result<TeamAgentMailPage, TeamAgentError> {
        unreachable!("GraphQL lists the index")
    }
    async fn mail_message(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<TeamAgentMail, TeamAgentError> {
        self.admit(&receipt, format!("html {message_id}"))?;
        Ok(TeamAgentMail {
            id: message_id.to_owned(),
            thread_id: None,
            direction: TeamAgentMailDirection::Inbound,
            from: "vendor@example.com".to_owned(),
            to: vec![],
            cc: vec![],
            subject: "Invoice".to_owned(),
            text_body: Some("Attached.".to_owned()),
            html_body: Some("<p>Attached.</p><blockquote>Send it?</blockquote>".to_owned()),
            replyless_html_body: Some("<p>Attached.</p>".to_owned()),
            created_at: None,
        })
    }
    async fn mail_index(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        after: Option<TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        self.admit(
            &receipt,
            format!(
                "index after {}",
                after.map_or("start".to_owned(), |after| after.message_id)
            ),
        )?;
        Ok(TeamAgentMailIndexPage {
            messages: vec![queued(), entry("msg-1", None)],
            next: Some(TeamAgentMailCursor {
                at: Utc.with_ymd_and_hms(2026, 11, 30, 9, 0, 0).unwrap(),
                message_id: "msg-1".to_owned(),
            }),
        })
    }
    async fn mail_entry(
        &self,
        receipt: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<TeamAgentMailEntry, TeamAgentError> {
        self.admit(&receipt, format!("entry {message_id}"))?;
        match message_id {
            "msg-1" => Ok(entry("msg-1", Some("Attached.\n\nAda"))),
            _ => Err(TeamAgentError::MessageNotFound),
        }
    }
    async fn costs(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: Option<CostMonth>,
    ) -> Result<TeamAgentCosts, TeamAgentError> {
        unreachable!("not read here")
    }
}

/// `GraphqlUser`'s two fields, for a viewer named per request.
struct Query;

#[Object]
impl Query {
    async fn team_agent_mailbox(
        &self,
        ctx: &async_graphql::Context<'_>,
        agent_id: ID,
    ) -> async_graphql::Result<Option<GraphqlTeamAgentMailbox>> {
        let viewer = ctx.data::<MacroUserIdStr<'static>>()?;
        resolve_team_agent_mailbox(ctx, viewer, agent_id).await
    }

    async fn team_agent_mail_message(
        &self,
        ctx: &async_graphql::Context<'_>,
        id: ID,
    ) -> async_graphql::Result<Option<GraphqlTeamAgentMailMessage>> {
        let viewer = ctx.data::<MacroUserIdStr<'static>>()?;
        resolve_team_agent_mail_message(ctx, viewer, id).await
    }
}

async fn run(oversight: &Arc<Oversight>, viewer: &str, query: &str) -> async_graphql::Response {
    let schema = Schema::build(Query, EmptyMutation, EmptySubscription)
        .data(TeamAgentMailGraphqlContext::new(
            oversight.clone(),
            Arc::new(Teams),
        ))
        .finish();
    schema
        .execute(async_graphql::Request::new(query).data(user(viewer)))
        .await
}

const MAILBOX: &str = r#"{
  teamAgentMailbox(agentId: "macro|ada-1@agents.macro.invalid") {
    id address setup { state }
    messages {
      messages { id messageId direction sendState sendAt injectionRisk preview }
      nextCursor
    }
  }
}"#;

#[tokio::test]
async fn an_admin_lists_their_agents_mail_from_the_index_without_bodies() {
    let oversight = Arc::new(Oversight::default());

    let response = run(&oversight, ADMIN, MAILBOX).await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let mailbox = &data["teamAgentMailbox"];
    assert_eq!(mailbox["id"], AGENT);
    assert_eq!(mailbox["address"], "ada@example.net");
    assert_eq!(mailbox["setup"]["state"], "READY");
    let messages = mailbox["messages"]["messages"].as_array().unwrap();
    assert_eq!(messages[0]["messageId"], "queued-k1");
    assert_eq!(messages[0]["direction"], "OUTBOUND");
    assert_eq!(messages[0]["sendState"], "QUEUED");
    assert_eq!(messages[0]["sendAt"], "2026-11-30T11:00:00+00:00");
    assert_eq!(messages[1]["messageId"], "msg-1");
    assert_eq!(messages[1]["sendState"], serde_json::Value::Null);
    assert_eq!(messages[1]["injectionRisk"], "LOW");
    assert_ne!(messages[0]["id"], messages[1]["id"]);
    assert!(mailbox["messages"]["nextCursor"].is_string());
    // A page reads no body.
    assert_eq!(
        *oversight.reads.lock().unwrap(),
        vec!["mailbox".to_owned(), "index after start".to_owned()]
    );
}

#[tokio::test]
async fn the_next_page_starts_after_the_cursor() {
    let oversight = Arc::new(Oversight::default());
    let first = run(&oversight, ADMIN, MAILBOX)
        .await
        .data
        .into_json()
        .unwrap();
    let cursor = first["teamAgentMailbox"]["messages"]["nextCursor"]
        .as_str()
        .unwrap()
        .to_owned();

    let next = run(
        &oversight,
        ADMIN,
        &format!(
            r#"{{ teamAgentMailbox(agentId: "{AGENT}") {{ messages(after: "{cursor}") {{ nextCursor }} }} }}"#
        ),
    )
    .await;
    let bad = run(
        &oversight,
        ADMIN,
        &format!(
            r#"{{ teamAgentMailbox(agentId: "{AGENT}") {{ messages(after: "nonsense") {{ nextCursor }} }} }}"#
        ),
    )
    .await;

    assert!(next.errors.is_empty(), "{:?}", next.errors);
    assert_eq!(oversight.reads.lock().unwrap()[3], "index after msg-1");
    assert_eq!(bad.errors.len(), 1);
}

#[tokio::test]
async fn an_opened_message_reads_its_text_from_the_index_and_its_html_once() {
    let oversight = Arc::new(Oversight::default());
    let listed = run(&oversight, ADMIN, MAILBOX)
        .await
        .data
        .into_json()
        .unwrap();
    let id = listed["teamAgentMailbox"]["messages"]["messages"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    oversight.reads.lock().unwrap().clear();

    let response = run(
        &oversight,
        ADMIN,
        &format!(
            r#"{{ teamAgentMailMessage(id: "{id}") {{ id subject textBody htmlBody replylessHtmlBody }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let message = &data["teamAgentMailMessage"];
    assert_eq!(message["id"], id);
    assert_eq!(message["textBody"], "Attached.\n\nAda");
    assert_eq!(
        message["htmlBody"],
        "<p>Attached.</p><blockquote>Send it?</blockquote>"
    );
    assert_eq!(message["replylessHtmlBody"], "<p>Attached.</p>");
    assert_eq!(
        *oversight.reads.lock().unwrap(),
        vec!["entry msg-1".to_owned(), "html msg-1".to_owned()]
    );
}

#[tokio::test]
async fn a_queued_send_has_no_html_to_read() {
    let oversight = Arc::new(Oversight::default());

    let response = run(
        &oversight,
        ADMIN,
        &format!(
            r#"{{ teamAgentMailbox(agentId: "{AGENT}") {{ messages {{ messages {{ messageId htmlBody }} }} }} }}"#
        ),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let messages = data["teamAgentMailbox"]["messages"]["messages"]
        .as_array()
        .unwrap();
    assert_eq!(messages[0]["htmlBody"], serde_json::Value::Null);
    assert!(
        !oversight
            .reads
            .lock()
            .unwrap()
            .contains(&"html queued-k1".to_owned())
    );
}

/// The mailbox, its pages and its bodies are for the agent's team admins:
/// a member of the team, and an admin of another team, read nothing at all.
#[tokio::test]
async fn a_member_and_another_teams_admin_read_nothing() {
    let oversight = Arc::new(Oversight::default());
    let listed = run(&oversight, ADMIN, MAILBOX)
        .await
        .data
        .into_json()
        .unwrap();
    let id = listed["teamAgentMailbox"]["messages"]["messages"][1]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    oversight.reads.lock().unwrap().clear();
    let message = format!(r#"{{ teamAgentMailMessage(id: "{id}") {{ textBody htmlBody }} }}"#);

    for viewer in [MEMBER, OTHER_ADMIN] {
        let mailbox = run(&oversight, viewer, MAILBOX).await;
        let opened = run(&oversight, viewer, &message).await;

        assert!(mailbox.errors.is_empty(), "{viewer}: {:?}", mailbox.errors);
        assert!(opened.errors.is_empty(), "{viewer}: {:?}", opened.errors);
        assert_eq!(
            mailbox.data.into_json().unwrap()["teamAgentMailbox"],
            serde_json::Value::Null,
            "{viewer}"
        );
        assert_eq!(
            opened.data.into_json().unwrap()["teamAgentMailMessage"],
            serde_json::Value::Null,
            "{viewer}"
        );
    }
    assert!(oversight.reads.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_id_that_names_no_message_reads_null() {
    let oversight = Arc::new(Oversight::default());

    let response = run(
        &oversight,
        ADMIN,
        r#"{ teamAgentMailMessage(id: "not-a-key") { id } }"#,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["teamAgentMailMessage"],
        serde_json::Value::Null
    );
    assert!(oversight.reads.lock().unwrap().is_empty());
}

/// The process's hint fan-out, telling the test each time a subscription
/// opens on it.
#[derive(Default)]
struct Hints {
    realtime: AgentMailRealtime,
    opened: Notify,
}

impl MailHints for Hints {
    fn subscribe(&self, agent: MacroUserIdStr<'static>) -> BroadcastSubscription<MailHint> {
        let subscription = self.realtime.subscribe(agent);
        self.opened.notify_one();
        subscription
    }
}

const UPDATES: &str = r#"subscription {
  teamAgentMailUpdates(agentId: "macro|ada-1@agents.macro.invalid") {
    __typename
    ... on TeamAgentMailMessage { id messageId textBody }
    ... on GraphqlCacheDeletion { graphqlTypeName entityId }
  }
}"#;

fn subscribe(
    oversight: &Arc<Oversight>,
    hints: &Arc<Hints>,
    viewer: &str,
) -> impl futures::Stream<Item = async_graphql::Response> + Send + Unpin + 'static {
    let schema = Schema::build(Query, EmptyMutation, TeamAgentMailSubscriptionRoot)
        .data(TeamAgentMailGraphqlContext::new(
            oversight.clone(),
            Arc::new(Teams),
        ))
        .data(TeamAgentMailHints(hints.clone()))
        .finish();
    schema.execute_stream(async_graphql::Request::new(UPDATES).data(user(viewer)))
}

/// A hint names messages, not what they hold: an admin hears each one as
/// they would read it now, and one that is gone (a cancelled queued send)
/// as a deletion of its cached record.
#[tokio::test]
async fn an_admin_hears_each_changed_message_as_it_reads_now_and_a_gone_one_as_a_deletion() {
    let oversight = Arc::new(Oversight::default());
    let hints = Arc::new(Hints::default());
    let mut updates = subscribe(&oversight, &hints, ADMIN);
    let next = tokio::spawn(async move { updates.next().await });
    hints.opened.notified().await;

    let delivered = hints.realtime.distribute(MailHint {
        agent: user(AGENT),
        message_ids: vec!["msg-1".to_owned(), "queued-k1".to_owned()],
        origin: None,
    });
    let response = next.await.unwrap().expect("an update");

    assert_eq!(delivered, 1);
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let gone = message_key(&user(AGENT), "queued-k1");
    assert_eq!(
        response.data.into_json().unwrap(),
        serde_json::json!({
            "teamAgentMailUpdates": [
                {
                    "__typename": "TeamAgentMailMessage",
                    "id": message_key(&user(AGENT), "msg-1").as_str(),
                    "messageId": "msg-1",
                    "textBody": "Attached.\n\nAda",
                },
                {
                    "__typename": "GraphqlCacheDeletion",
                    "graphqlTypeName": "TeamAgentMailMessage",
                    "entityId": gone.as_str(),
                },
            ],
        })
    );
    assert_eq!(
        *oversight.reads.lock().unwrap(),
        vec![
            "mailbox".to_owned(),
            "entry msg-1".to_owned(),
            "entry queued-k1".to_owned(),
        ]
    );
}

/// Only the agent's team admins may watch its mailbox: anyone else is
/// refused before a subscription opens, so no hint ever reaches them.
#[tokio::test]
async fn a_member_and_another_teams_admin_are_refused_before_subscribing() {
    let oversight = Arc::new(Oversight::default());
    let hints = Arc::new(Hints::default());

    for viewer in [MEMBER, OTHER_ADMIN] {
        let mut updates = subscribe(&oversight, &hints, viewer);

        let refused = updates.next().await.expect("an answer");
        let after = updates.next().await;
        let delivered = hints.realtime.distribute(MailHint {
            agent: user(AGENT),
            message_ids: vec!["msg-1".to_owned()],
            origin: None,
        });

        assert_eq!(refused.errors.len(), 1, "{viewer}");
        let code = refused.errors[0]
            .extensions
            .as_ref()
            .and_then(|extensions| extensions.get("code"))
            .cloned();
        assert_eq!(
            code,
            Some(async_graphql::Value::from("NOT_FOUND")),
            "{viewer}"
        );
        assert!(after.is_none(), "{viewer}");
        assert_eq!(delivered, 0, "{viewer}");
    }
    assert!(oversight.reads.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_hint_for_another_agent_is_not_delivered() {
    let oversight = Arc::new(Oversight::default());
    let hints = Arc::new(Hints::default());
    let mut updates = subscribe(&oversight, &hints, ADMIN);
    let next = tokio::spawn(async move { updates.next().await });
    hints.opened.notified().await;

    let to_other = hints.realtime.distribute(MailHint {
        agent: user("macro|ben-2@agents.macro.invalid"),
        message_ids: vec!["msg-9".to_owned()],
        origin: None,
    });
    hints.realtime.distribute(MailHint {
        agent: user(AGENT),
        message_ids: vec!["msg-1".to_owned()],
        origin: None,
    });
    let response = next.await.unwrap().expect("an update");

    assert_eq!(to_other, 0);
    let data = response.data.into_json().unwrap();
    let updates = data["teamAgentMailUpdates"].as_array().unwrap();
    assert_eq!(updates.len(), 1);
    assert_eq!(updates[0]["messageId"], "msg-1");
    assert!(
        !oversight
            .reads
            .lock()
            .unwrap()
            .contains(&"entry msg-9".to_owned())
    );
}
