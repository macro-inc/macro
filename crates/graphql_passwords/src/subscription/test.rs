//! What one subscriber hears for each hint, over a stand-in for the vault's
//! reads: entities they can see, deletions for what they can't, and an end.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use async_graphql::Value;
use broadcast::ExitReason;
use chrono::Utc;
use futures::StreamExt;
use macro_user_id::cowlike::CowLike;
use password_events::vault::{
    AgentAccessChangedMetadata, ItemsChangedMetadata, PasswordVaultTopicEvent,
};
use passwords::domain::models::{ItemKind, ItemMetadata, ItemView};

use super::*;

const TEAM: TeamId = TeamId(Uuid::from_u128(1));

/// The vault as one subscriber sees it: admission, items and review access.
struct FakeReads {
    member: Mutex<Result<(), Error>>,
    items: Mutex<HashMap<Uuid, Result<VaultItem, Error>>>,
    /// The subscriber reviews no item: every review page is refused.
    reviews_refused: bool,
}

impl VaultReads for FakeReads {
    async fn vault_member(&self, _: &Actor, _: TeamId) -> Result<(), Error> {
        *self.member.lock().expect("fixture lock")
    }
    async fn vault_item(&self, _: &Actor, _: TeamId, item: ItemId) -> Result<VaultItem, Error> {
        self.items
            .lock()
            .expect("fixture lock")
            .get(&item.0)
            .cloned()
            .unwrap_or(Err(Error::NotFound))
    }
    async fn folders(&self, _: &Actor, _: TeamId) -> Result<Vec<Folder>, Error> {
        Ok(vec![])
    }
    async fn item_review_page(
        &self,
        _: &Actor,
        _: TeamId,
        _: ItemId,
        _: Option<MacroUserIdStr<'static>>,
    ) -> Result<AgentAccessRequestPage, AgentError> {
        if self.reviews_refused {
            return Err(AgentError::Forbidden);
        }
        Ok(AgentAccessRequestPage {
            requests: vec![],
            next_cursor: None,
        })
    }
}

fn actor() -> Actor {
    Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|member@example.test")
            .expect("valid fixture")
            .into_owned(),
    }
}

fn visible(id: Uuid) -> VaultItem {
    let now = Utc::now();
    VaultItem {
        view: ItemView {
            metadata: ItemMetadata {
                id: ItemId(id),
                team_id: TEAM,
                name: "Visible login".into(),
                kind: ItemKind::Login,
                url: None,
                folder_id: None,
                favorite: false,
                version: 1,
                has_totp: false,
                shared: true,
                share_count: 1,
                created_at: now,
                updated_at: now,
                last_used_at: None,
            },
            can_manage: false,
            can_edit: false,
            shared_with_team: true,
            credential_use: None,
        },
        creator_id: actor().user_id,
        grants: vec![],
    }
}

/// A subscription fed `hints`, then closed for `exit` once they are read.
fn subscribe(
    reads: FakeReads,
    hints: Vec<PasswordVaultTopicEvent>,
    exit: ExitReason,
) -> impl Stream<Item = async_graphql::Result<Vec<GraphqlPasswordVaultUpdate>>> {
    let (sender, receiver) = tokio::sync::mpsc::channel(hints.len().max(1));
    for event in hints {
        sender
            .try_send(VaultHint {
                event,
                origin: None,
            })
            .expect("room for the fixture's hints");
    }
    drop(sender);
    let (exit_sender, exit_receiver) = tokio::sync::oneshot::channel();
    exit_sender.send(exit).expect("exit reason");
    vault_update_stream(
        Arc::new(reads),
        actor(),
        TEAM,
        BroadcastSubscription::from_parts(receiver, exit_receiver),
    )
}

fn code(error: &async_graphql::Error) -> Option<&Value> {
    error
        .extensions
        .as_ref()
        .and_then(|extensions| extensions.get("code"))
}

fn deletion(update: &GraphqlPasswordVaultUpdate) -> Option<(&str, &str)> {
    match update {
        GraphqlPasswordVaultUpdate::Deletion(deletion) => Some((
            deletion.graphql_type_name.as_str(),
            deletion.entity_id.as_str(),
        )),
        _ => None,
    }
}

#[tokio::test]
async fn an_item_the_subscriber_can_no_longer_see_arrives_as_a_deletion_only() {
    let shown = Uuid::from_u128(10);
    let hidden = Uuid::from_u128(11);
    let reads = FakeReads {
        member: Mutex::new(Ok(())),
        items: Mutex::new(HashMap::from([
            (shown, Ok(visible(shown))),
            (hidden, Err(Error::NotFound)),
        ])),
        reviews_refused: false,
    };
    let stream = subscribe(
        reads,
        vec![PasswordVaultTopicEvent::ItemsChanged(
            ItemsChangedMetadata {
                vault_id: TEAM.0,
                item_ids: vec![shown, hidden],
            },
        )],
        ExitReason::SenderClosed,
    );
    futures::pin_mut!(stream);

    let listening = stream.next().await.expect("listening frame").expect("ok");
    assert!(listening.is_empty());
    let updates = stream.next().await.expect("the hint").expect("ok");
    assert!(matches!(updates[0], GraphqlPasswordVaultUpdate::Item(_)));
    // The hidden item is only its typename and id: no name, nothing else.
    assert_eq!(
        deletion(&updates[1]),
        Some(("PasswordItem", hidden.to_string().as_str()))
    );
}

#[tokio::test]
async fn losing_the_vault_ends_the_stream_with_not_found() {
    let reads = FakeReads {
        member: Mutex::new(Err(Error::NotFound)),
        items: Mutex::new(HashMap::new()),
        reviews_refused: false,
    };
    let stream = subscribe(
        reads,
        vec![PasswordVaultTopicEvent::ItemsChanged(
            ItemsChangedMetadata {
                vault_id: TEAM.0,
                item_ids: vec![Uuid::from_u128(10)],
            },
        )],
        ExitReason::SenderClosed,
    );
    futures::pin_mut!(stream);

    assert!(
        stream
            .next()
            .await
            .expect("listening")
            .expect("ok")
            .is_empty()
    );
    let Some(Err(ended)) = stream.next().await else {
        panic!("the stream ends with an error");
    };
    assert_eq!(code(&ended), Some(&Value::from("NOT_FOUND")));
    assert!(stream.next().await.is_none());
}

#[tokio::test]
async fn a_request_the_subscriber_does_not_review_arrives_as_a_deletion() {
    let item = Uuid::from_u128(10);
    let request = Uuid::from_u128(20);
    let reads = FakeReads {
        member: Mutex::new(Ok(())),
        items: Mutex::new(HashMap::from([(item, Ok(visible(item)))])),
        reviews_refused: true,
    };
    let stream = subscribe(
        reads,
        vec![PasswordVaultTopicEvent::AgentAccessChanged(
            AgentAccessChangedMetadata {
                vault_id: TEAM.0,
                item_id: item,
                request_id: Some(request),
            },
        )],
        ExitReason::SenderClosed,
    );
    futures::pin_mut!(stream);

    stream.next().await.expect("listening").expect("ok");
    let updates = stream.next().await.expect("the hint").expect("ok");
    assert!(matches!(updates[0], GraphqlPasswordVaultUpdate::Item(_)));
    assert_eq!(
        deletion(&updates[1]),
        Some(("PasswordAgentAccessRequest", request.to_string().as_str()))
    );
}

#[tokio::test]
async fn a_subscriber_that_falls_behind_is_told_to_resubscribe() {
    let reads = FakeReads {
        member: Mutex::new(Ok(())),
        items: Mutex::new(HashMap::new()),
        reviews_refused: false,
    };
    let stream = subscribe(reads, vec![], ExitReason::SlowConsumer);
    futures::pin_mut!(stream);

    stream.next().await.expect("listening").expect("ok");
    let Some(Err(ended)) = stream.next().await else {
        panic!("the stream ends with an error");
    };
    assert_eq!(code(&ended), Some(&Value::from("UNAVAILABLE")));
    let retryable = ended
        .extensions
        .as_ref()
        .and_then(|extensions| extensions.get("retryable"));
    assert_eq!(retryable, Some(&Value::from(true)));
}
