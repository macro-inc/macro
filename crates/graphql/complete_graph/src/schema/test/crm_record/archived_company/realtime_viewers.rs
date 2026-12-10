//! A CRM record's realtime patch names only the record. Each recipient's
//! subscription reads it as that recipient, so what one viewer sees (their
//! own last view, an archived record only admins keep) never reaches another.

use async_graphql::futures_util::{StreamExt as _, pin_mut};
use soup_realtime_core::models::Patch;

use super::*;

type RealtimeCrmSchema = SoupSchema<
    RealCrmSoupService,
    ViewerSubscriptions,
    NoopWebSocketNotificationSubscriptionService,
    graphql_activity::NoOpActivitySubscriptionService,
    CountingEmailService,
    RoleTeamAccessService,
    FakeAuthorizationService,
    RoleTestState,
    NoOpEntityPropertyWriter,
    UnavailableEntityMutationService,
    graphql_favorite::NoOpFavoriteMutationService,
    NoOpChannelActivityMutationService,
    NoOpNotificationMutationService,
    NoOpSoupNotificationEdgeReader,
    RecordingPropertiesReader,
    RecordingEmailContentReader,
    graphql_favorite::NoOpEntityFavoriteEdgeReader,
    graphql_permission::NoOpEntityPermissionEdgeReader,
    RecordingActivityReader,
>;

type Receivers =
    HashMap<&'static str, tokio::sync::mpsc::Receiver<Patch<entity_kind::Entity<'static>>>>;

/// One patch stream per viewer, as the Soup consumer keys them.
#[derive(Clone, Default)]
struct ViewerSubscriptions(Arc<Mutex<Receivers>>);

impl SoupRealtimeSubscriptionService for ViewerSubscriptions {
    fn subscribe(
        &self,
        user_id: MacroUserIdStr<'static>,
    ) -> tokio::sync::mpsc::Receiver<Patch<entity_kind::Entity<'static>>> {
        self.0
            .lock()
            .unwrap()
            .remove(user_id.as_ref())
            .expect("each viewer subscribes once")
    }
}

const SUBSCRIPTION: &str = "subscription { soupUpdates { __typename \
    ... on SoupUpdated { item { __typename ... on GraphqlSoupCrmCompany { id hidden viewedAt } } } \
    ... on GraphqlCacheDeletion { graphqlTypeName entityId } } }";

#[tokio::test]
async fn one_patch_reaches_each_viewer_as_they_see_the_record() {
    let shown = test_company(1, "Acme Active", false);
    let archived = test_company(2, "Zulu Archived", true);
    let (shown_id, archived_id) = (shown.company.id, archived.company.id);
    let admin_viewed = DateTime::from_timestamp(1_700_000_500, 0).unwrap();
    let soup = real_crm_soup(
        vec![shown, archived],
        vec![(ADMIN_USER, shown_id, admin_viewed)],
    );
    let subscriptions = ViewerSubscriptions::default();
    let mut senders = HashMap::new();
    for viewer in [ADMIN_USER, MEMBER_USER] {
        let (sender, receiver) = tokio::sync::mpsc::channel(4);
        subscriptions.0.lock().unwrap().insert(viewer, receiver);
        senders.insert(viewer, sender);
    }
    let entity_access = Arc::new(RoleTeamAccessService::new());
    let schema: RealtimeCrmSchema = build_schema_with_services(
        soup.clone(),
        subscriptions,
        NoopWebSocketNotificationSubscriptionService,
        graphql_activity::NoOpActivitySubscriptionService,
    );

    let mut seen = HashMap::new();
    for viewer in [ADMIN_USER, MEMBER_USER] {
        let request = async_graphql::Request::new(SUBSCRIPTION)
            .data(MacroUserIdStr::parse_from_str(viewer).unwrap())
            .data(graphql_soup::PrimarySoupItemLoader::new(
                soup.clone(),
                Arc::new(CountingEmailService::default()),
                entity_access.as_ref().clone(),
            ));
        let responses = schema.execute_stream(request);
        pin_mut!(responses);
        let sender = &senders[viewer];
        for id in [archived_id, shown_id] {
            sender
                .send(Patch::Updated(
                    KindEntityType::CrmCompany.with_entity_string(id.to_string()),
                ))
                .await
                .expect("subscription remains open");
        }
        let mut items = Vec::new();
        while !items
            .iter()
            .any(|item: &serde_json::Value| item["id"] == shown_id.to_string())
        {
            let response = responses.next().await.expect("subscription response");
            assert!(
                response.errors.is_empty(),
                "{viewer}: {:?}",
                response.errors
            );
            let data = response.data.into_json().unwrap();
            for update in data["soupUpdates"].as_array().unwrap() {
                assert_eq!(update["__typename"], "SoupUpdated", "{viewer}: {update}");
                items.push(update["item"].clone());
            }
        }
        seen.insert(viewer, items);
    }

    assert_eq!(
        seen[ADMIN_USER],
        vec![
            serde_json::json!({
                "__typename": "GraphqlSoupCrmCompany",
                "id": archived_id.to_string(),
                "hidden": true,
                "viewedAt": null,
            }),
            serde_json::json!({
                "__typename": "GraphqlSoupCrmCompany",
                "id": shown_id.to_string(),
                "hidden": false,
                "viewedAt": admin_viewed.to_rfc3339(),
            }),
        ],
        "the admin keeps the archived company and sees their own last view"
    );
    assert_eq!(
        seen[MEMBER_USER],
        vec![serde_json::json!({
            "__typename": "GraphqlSoupCrmCompany",
            "id": shown_id.to_string(),
            "hidden": false,
            "viewedAt": null,
        })],
        "the member gets no archived row and none of the admin's view"
    );
}
