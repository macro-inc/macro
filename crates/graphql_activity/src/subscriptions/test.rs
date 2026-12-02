use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use activity::{
    Action, Activity, ActivityRecord, ActivitySubscription, Actor, CommonAction, RecordedAction,
};
use async_graphql::{EmptyMutation, Object, Schema};
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use uuid::Uuid;

use super::*;

struct Query;

#[Object]
impl Query {
    async fn value(&self) -> bool {
        true
    }
}

struct TestSubscriptionService {
    subscriptions: Mutex<VecDeque<ActivitySubscription>>,
}

impl ActivitySubscriptionService for TestSubscriptionService {
    fn subscribe(&self, _user_id: MacroUserIdStr<'static>) -> ActivitySubscription {
        self.subscriptions
            .lock()
            .expect("subscription lock")
            .pop_front()
            .expect("subscription opened once")
    }
}

fn subscription(
    exit: ActivitySubscriptionExit,
) -> (
    tokio::sync::mpsc::Sender<ActivitySubscriptionUpdate>,
    ActivitySubscription,
) {
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    let (exit_sender, exit_receiver) = tokio::sync::oneshot::channel();
    exit_sender.send(exit).expect("exit receiver remains open");
    (
        sender,
        ActivitySubscription::from_parts(receiver, exit_receiver),
    )
}

fn record(user_id: &MacroUserIdStr<'static>) -> ActivityRecord {
    let activity = Activity::common(
        Uuid::from_u128(7),
        0,
        Actor::new_from_user(user_id.clone()),
        None,
        EntityType::Document,
        "doc-1",
        CommonAction::Edited,
        Utc::now(),
    );
    ActivityRecord {
        agent_correlation_id: activity.agent_correlation_id,
        agent_verb: activity.agent_verb,
        id: activity.id,
        actor: activity.actor.clone(),
        subject_id: activity.subject_id.clone(),
        entity_type: activity.entity_type,
        entity_id: activity.entity_id.clone(),
        action: RecordedAction::Known(Action::Edited),
        occurred_at: activity.occurred_at,
    }
}

#[tokio::test]
async fn activity_updates_streams_recorded_events() {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap();
    let (sender, subscription) = subscription(ActivitySubscriptionExit::Closed);
    let service = TestSubscriptionService {
        subscriptions: Mutex::new(VecDeque::from([subscription])),
    };
    let schema = Schema::build(
        Query,
        EmptyMutation,
        ActivitySubscriptionRoot::<
            _,
            entity_access::domain::ports::NoOpEntityAccessService,
            Arc<entity_access::domain::ports::NoOpEntityAccessService>,
        >::new(service),
    );
    let schema = schema
        .data(Arc::new(PassThroughActivityPayloads) as Arc<dyn activity::ActivityPayloadVisibility>)
        .data(Arc::new(
            entity_access::domain::ports::NoOpEntityAccessService,
        ))
        .finish();
    let mut responses = Box::pin(schema.execute_stream(
        async_graphql::Request::new(
            "subscription { activityUpdates { __typename ... on GraphqlActivityEvent { id entityType entityId action { __typename } } } }",
        )
        .data(user_id.clone()),
    ));

    let record = record(&user_id);
    let record_id = record.id;
    sender
        .send(ActivitySubscriptionUpdate::Updated(Arc::new(record)))
        .await
        .expect("subscription remains open");

    let response = futures::StreamExt::next(&mut responses)
        .await
        .expect("subscription response");
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().expect("response data is JSON");
    assert_eq!(data["activityUpdates"]["id"], record_id.to_string());
    assert_eq!(data["activityUpdates"]["entityType"], "DOCUMENT");
    assert_eq!(data["activityUpdates"]["entityId"], "doc-1");
    assert_eq!(
        data["activityUpdates"]["action"]["__typename"],
        "GraphqlActivityEdited"
    );
}

#[tokio::test]
async fn activity_updates_streams_content_free_invalidation() {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap();
    let (sender, subscription) = subscription(ActivitySubscriptionExit::Closed);
    let service = TestSubscriptionService {
        subscriptions: Mutex::new(VecDeque::from([subscription])),
    };
    let schema = Schema::build(
        Query,
        EmptyMutation,
        ActivitySubscriptionRoot::<
            _,
            entity_access::domain::ports::NoOpEntityAccessService,
            Arc<entity_access::domain::ports::NoOpEntityAccessService>,
        >::new(service),
    );
    let schema = schema
        .data(Arc::new(PassThroughActivityPayloads) as Arc<dyn activity::ActivityPayloadVisibility>)
        .data(Arc::new(
            entity_access::domain::ports::NoOpEntityAccessService,
        ))
        .finish();
    let mut responses = Box::pin(schema.execute_stream(
        async_graphql::Request::new(
            "subscription { activityUpdates { __typename ... on GraphqlActivityInvalidation { refresh entityIds } } }",
        )
        .data(user_id),
    ));

    sender
        .send(ActivitySubscriptionUpdate::Invalidated {
            entity_ids: Some(vec!["doc-1".to_owned()]),
        })
        .await
        .expect("subscription remains open");

    let response = futures::StreamExt::next(&mut responses)
        .await
        .expect("subscription response");
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().expect("response data is JSON");
    assert_eq!(
        data["activityUpdates"]["__typename"],
        "GraphqlActivityInvalidation"
    );
    assert_eq!(data["activityUpdates"]["refresh"], true);
    assert_eq!(
        data["activityUpdates"]["entityIds"],
        serde_json::json!(["doc-1"])
    );
}

#[tokio::test]
async fn activity_updates_reports_slow_consumers() {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap();
    let (sender, subscription) = subscription(ActivitySubscriptionExit::SlowConsumer);
    drop(sender);
    let service = TestSubscriptionService {
        subscriptions: Mutex::new(VecDeque::from([subscription])),
    };
    let schema = Schema::build(
        Query,
        EmptyMutation,
        ActivitySubscriptionRoot::<
            _,
            entity_access::domain::ports::NoOpEntityAccessService,
            Arc<entity_access::domain::ports::NoOpEntityAccessService>,
        >::new(service),
    );
    let schema = schema
        .data(Arc::new(PassThroughActivityPayloads) as Arc<dyn activity::ActivityPayloadVisibility>)
        .data(Arc::new(
            entity_access::domain::ports::NoOpEntityAccessService,
        ))
        .finish();
    let mut responses = Box::pin(
        schema.execute_stream(
            async_graphql::Request::new("subscription { activityUpdates { __typename } }")
                .data(user_id),
        ),
    );

    let response = futures::StreamExt::next(&mut responses)
        .await
        .expect("terminal error response");
    assert!(
        response
            .errors
            .iter()
            .any(|error| error.message.contains("too slow")),
        "{:?}",
        response.errors
    );
}

#[tokio::test]
async fn activity_updates_requires_an_authenticated_user() {
    let service = TestSubscriptionService {
        subscriptions: Mutex::new(VecDeque::new()),
    };
    let schema = Schema::build(
        Query,
        EmptyMutation,
        ActivitySubscriptionRoot::<
            _,
            entity_access::domain::ports::NoOpEntityAccessService,
            Arc<entity_access::domain::ports::NoOpEntityAccessService>,
        >::new(service),
    );
    let schema = schema
        .data(Arc::new(PassThroughActivityPayloads) as Arc<dyn activity::ActivityPayloadVisibility>)
        .data(Arc::new(
            entity_access::domain::ports::NoOpEntityAccessService,
        ))
        .finish();
    let mut responses = Box::pin(schema.execute_stream(async_graphql::Request::new(
        "subscription { activityUpdates { __typename } }",
    )));

    let response = futures::StreamExt::next(&mut responses)
        .await
        .expect("error response");
    assert!(!response.errors.is_empty());
}

struct PassThroughActivityPayloads;
impl activity::ActivityPayloadVisibility for PassThroughActivityPayloads {
    fn filter_payloads(
        &self,
        _: Option<macro_user_id::user_id::MacroUserIdStr<'static>>,
        records: Vec<activity::ActivityRecord>,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Vec<activity::ActivityRecord>,
                        Box<dyn std::error::Error + Send + Sync>,
                    >,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { Ok(records) })
    }
}

struct DenyPayloads;
impl activity::ActivityPayloadVisibility for DenyPayloads {
    fn filter_payloads(
        &self,
        viewer: Option<MacroUserIdStr<'static>>,
        records: Vec<ActivityRecord>,
    ) -> std::pin::Pin<
        Box<
            dyn Future<
                    Output = Result<Vec<ActivityRecord>, Box<dyn std::error::Error + Send + Sync>>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            assert_eq!(viewer.unwrap().as_ref(), "macro|user@example.com");
            assert_eq!(records.len(), 1);
            Ok(Vec::new())
        })
    }
}

#[tokio::test]
async fn activity_updates_skip_payload_denied_rows_and_keep_invalidations() {
    let user_id = MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap();
    let (sender, subscription) = subscription(ActivitySubscriptionExit::Closed);
    let service = TestSubscriptionService {
        subscriptions: Mutex::new(VecDeque::from([subscription])),
    };
    let schema = Schema::build(
        Query,
        EmptyMutation,
        ActivitySubscriptionRoot::<
            _,
            entity_access::domain::ports::NoOpEntityAccessService,
            Arc<entity_access::domain::ports::NoOpEntityAccessService>,
        >::new(service),
    )
    .data(Arc::new(DenyPayloads) as Arc<dyn activity::ActivityPayloadVisibility>)
    .data(Arc::new(
        entity_access::domain::ports::NoOpEntityAccessService,
    ))
    .finish();
    let mut responses = Box::pin(schema.execute_stream(
        async_graphql::Request::new("subscription { activityUpdates { __typename ... on GraphqlActivityInvalidation { refresh } } }")
            .data(user_id.clone()),
    ));
    let sender_task = tokio::spawn(async move {
        sender
            .send(ActivitySubscriptionUpdate::Updated(Arc::new(record(
                &user_id,
            ))))
            .await
            .unwrap();
        sender
            .send(ActivitySubscriptionUpdate::Invalidated { entity_ids: None })
            .await
            .unwrap();
    });
    let response = futures::StreamExt::next(&mut responses).await.unwrap();
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["activityUpdates"]["refresh"],
        true
    );
    sender_task.await.unwrap();
}

struct UnavailablePayloads;

impl activity::ActivityPayloadVisibility for UnavailablePayloads {
    fn filter_payloads(
        &self,
        _: Option<MacroUserIdStr<'static>>,
        _: Vec<ActivityRecord>,
    ) -> activity::ActivityPayloadFuture<'_> {
        Box::pin(async { Err(std::io::Error::other("authorization unavailable").into()) })
    }
}

#[tokio::test]
async fn authorization_errors_close_the_stream_without_waiting_for_forwarder_exit() {
    for (entity_type, expected_error) in [
        (EntityType::CrmCompany, "activity access is unavailable"),
        (
            EntityType::Document,
            "activity payload access is unavailable",
        ),
    ] {
        let user_id = MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap();
        let (sender, receiver) = tokio::sync::mpsc::channel(1);
        let (exit_sender, exit_receiver) = tokio::sync::oneshot::channel();
        let service = TestSubscriptionService {
            subscriptions: Mutex::new(VecDeque::from([ActivitySubscription::from_parts(
                receiver,
                exit_receiver,
            )])),
        };
        let payloads: Arc<dyn activity::ActivityPayloadVisibility> =
            if entity_type == EntityType::CrmCompany {
                Arc::new(PassThroughActivityPayloads)
            } else {
                Arc::new(UnavailablePayloads)
            };
        let schema = Schema::build(
            Query,
            EmptyMutation,
            ActivitySubscriptionRoot::<
                _,
                entity_access::domain::ports::NoOpEntityAccessService,
                Arc<entity_access::domain::ports::NoOpEntityAccessService>,
            >::new(service),
        )
        .data(payloads)
        .data(Arc::new(
            entity_access::domain::ports::NoOpEntityAccessService,
        ))
        .finish();
        let mut responses = Box::pin(
            schema.execute_stream(
                async_graphql::Request::new("subscription { activityUpdates { __typename } }")
                    .data(user_id.clone()),
            ),
        );
        let mut event = record(&user_id);
        event.entity_type = entity_type;
        sender
            .send(ActivitySubscriptionUpdate::Updated(Arc::new(event)))
            .await
            .unwrap();
        let response = futures::StreamExt::next(&mut responses).await.unwrap();
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].message, expected_error);

        // The forwarder cannot signal an exit until the subscription drops its receiver.
        assert!(
            tokio::time::timeout(
                std::time::Duration::from_secs(1),
                futures::StreamExt::next(&mut responses),
            )
            .await
            .expect("authorization errors must close without a forwarder exit")
            .is_none()
        );
        assert!(sender.is_closed());
        assert!(exit_sender.is_closed());
    }
}
