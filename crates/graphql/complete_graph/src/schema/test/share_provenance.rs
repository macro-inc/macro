use super::*;
use {
    entity_access_core::models::EntityShareProvenance,
    entity_access_core::models::ShareProvenanceKind,
    entity_access_core::ports::EntityShareProvenanceLookup,
};

/// Answers share provenance from a fixed set and records each lookup's keys.
#[derive(Clone, Default)]
pub(super) struct RecordingShareProvenance {
    entries: Arc<Mutex<Vec<EntityShareProvenance>>>,
    lookups: Arc<Mutex<Vec<Vec<(Uuid, EntityType)>>>>,
}

impl RecordingShareProvenance {
    fn set_entries(&self, entries: Vec<EntityShareProvenance>) {
        *self.entries.lock().expect("provenance entries lock") = entries;
    }

    fn lookups(&self) -> Vec<Vec<(Uuid, EntityType)>> {
        self.lookups
            .lock()
            .expect("provenance lookups lock")
            .clone()
    }
}

impl EntityShareProvenanceLookup for RecordingShareProvenance {
    async fn get_entities_share_provenance(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<EntityShareProvenance>, AccessError> {
        self.lookups
            .lock()
            .expect("provenance lookups lock")
            .push(entities.to_vec());
        Ok(self
            .entries
            .lock()
            .expect("provenance entries lock")
            .iter()
            .filter(|entry| entities.contains(&(entry.entity_id, entry.entity_type)))
            .cloned()
            .collect())
    }
}

/// Lists fixed folders.
struct FixedFolders(Vec<SoupProject<()>>);

#[async_trait::async_trait]
impl graphql_soup::FoldersQueryReader for FixedFolders {
    async fn list_folders<'a>(
        &'a self,
        _user_id: &'a MacroUserIdStr<'static>,
    ) -> Result<Vec<SoupProject<()>>, graphql_soup::FoldersQueryError> {
        Ok(self.0.clone())
    }
}

const DOCUMENT: Uuid = Uuid::from_u128(0x11);
const PROJECT: Uuid = Uuid::from_u128(0x12);
const CHAT: Uuid = Uuid::from_u128(0x13);
const DATABASE: Uuid = Uuid::from_u128(0xdb100000_0000_0000_0000_000000000001);
const FORM: Uuid = Uuid::from_u128(0xf0000000_0000_0000_0000_000000000001);
const CHANNEL: Uuid = Uuid::from_u128(0xc1);
const DM: Uuid = Uuid::from_u128(0xc2);
const TEAM: Uuid = Uuid::from_u128(0xe1);

fn provenance(entity_id: Uuid, entity_type: EntityType) -> EntityShareProvenance {
    EntityShareProvenance {
        entity_id,
        entity_type,
        kind: ShareProvenanceKind::Direct,
        channel_id: None,
        channel_name: None,
        team_id: None,
        team_name: None,
    }
}

/// The chat has no grant of the viewer's own, so it has no provenance.
fn shared_page_provenance() -> Vec<EntityShareProvenance> {
    vec![
        provenance(DOCUMENT, EntityType::Document),
        EntityShareProvenance {
            kind: ShareProvenanceKind::Team,
            team_id: Some(TEAM),
            team_name: Some("Design".into()),
            ..provenance(PROJECT, EntityType::Project)
        },
        EntityShareProvenance {
            kind: ShareProvenanceKind::Channel,
            channel_id: Some(CHANNEL),
            channel_name: Some("planning".into()),
            ..provenance(DATABASE, EntityType::Database)
        },
        EntityShareProvenance {
            kind: ShareProvenanceKind::Dm,
            channel_id: Some(DM),
            ..provenance(FORM, EntityType::Form)
        },
    ]
}

fn shared_page() -> Vec<SoupItem<()>> {
    vec![
        soup_document(DOCUMENT),
        soup_project(PROJECT),
        soup_chat(CHAT),
        super::drive::roadmap(),
        super::drive::feature_requests(),
    ]
}

const SHARED_PAGE_QUERY: &str = r#"{ user { soup(input: {initial: {filters: {}}}) {
    items {
        __typename id
        ... on GraphqlSoupDocument { shareProvenance { kind channelId channelName teamId teamName } }
        ... on GraphqlSoupProject { shareProvenance { kind teamId teamName } }
        ... on GraphqlSoupChat { shareProvenance { kind } }
        ... on GraphqlSoupDatabase { shareProvenance { kind channelId channelName } }
        ... on GraphqlSoupForm { shareProvenance { kind channelId channelName } }
    }
} } }"#;

#[tokio::test]
async fn a_mixed_page_reads_its_share_provenance_in_one_lookup() {
    let harness = harness();
    harness.soup_service.set_raw_response(shared_page());
    harness
        .share_provenance
        .set_entries(shared_page_provenance());

    let response = harness.execute(SHARED_PAGE_QUERY).await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        async_graphql::value!({ "user": { "soup": { "items": [
            {
                "__typename": "GraphqlSoupDocument",
                "id": DOCUMENT.to_string(),
                "shareProvenance": {
                    "kind": "DIRECT", "channelId": null, "channelName": null,
                    "teamId": null, "teamName": null,
                },
            },
            {
                "__typename": "GraphqlSoupProject",
                "id": PROJECT.to_string(),
                "shareProvenance": { "kind": "TEAM", "teamId": TEAM.to_string(), "teamName": "Design" },
            },
            { "__typename": "GraphqlSoupChat", "id": CHAT.to_string(), "shareProvenance": null },
            {
                "__typename": "GraphqlSoupDatabase",
                "id": DATABASE.to_string(),
                "shareProvenance": {
                    "kind": "CHANNEL", "channelId": CHANNEL.to_string(), "channelName": "planning",
                },
            },
            {
                "__typename": "GraphqlSoupForm",
                "id": FORM.to_string(),
                "shareProvenance": { "kind": "DM", "channelId": DM.to_string(), "channelName": null },
            },
        ] } } })
    );
    let lookups = harness.share_provenance.lookups();
    assert_eq!(lookups.len(), 1, "{lookups:?}");
    assert_eq!(lookups[0].len(), 5, "{lookups:?}");
    assert_eq!(
        lookups[0]
            .iter()
            .copied()
            .collect::<std::collections::HashSet<_>>(),
        std::collections::HashSet::from([
            (DOCUMENT, EntityType::Document),
            (PROJECT, EntityType::Project),
            (CHAT, EntityType::Chat),
            (DATABASE, EntityType::Database),
            (FORM, EntityType::Form),
        ])
    );
}

#[tokio::test]
async fn a_page_that_does_not_select_share_provenance_does_not_look_it_up() {
    let harness = harness();
    harness.soup_service.set_raw_response(shared_page());
    harness
        .share_provenance
        .set_entries(shared_page_provenance());

    let response = harness
        .execute(r#"{ user { soup(input: {initial: {filters: {}}}) { items { id } } } }"#)
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert!(harness.share_provenance.lookups().is_empty());
}

#[tokio::test]
async fn folders_read_their_share_provenance_in_one_lookup() {
    let harness = harness();
    let shared = Uuid::from_u128(0x21);
    let owned = Uuid::from_u128(0x22);
    harness
        .share_provenance
        .set_entries(vec![EntityShareProvenance {
            kind: ShareProvenanceKind::Team,
            team_id: Some(TEAM),
            team_name: Some("Design".into()),
            ..provenance(shared, EntityType::Project)
        }]);
    let folders = [shared, owned]
        .into_iter()
        .map(|id| match soup_project(id) {
            SoupItem::Project(project) => project,
            _ => unreachable!("soup_project builds a project"),
        })
        .collect();

    let response = harness
        .schema
        .execute(
            harness
                .request(
                    "{ user { folders { id shareProvenance { kind teamName } } } }",
                    authenticated_parts(),
                )
                .data(graphql_soup::FoldersQuery::new(FixedFolders(folders))),
        )
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        async_graphql::value!({ "user": { "folders": [
            { "id": shared.to_string(), "shareProvenance": { "kind": "TEAM", "teamName": "Design" } },
            { "id": owned.to_string(), "shareProvenance": null },
        ] } })
    );
    assert_eq!(harness.share_provenance.lookups().len(), 1);
}
