use super::*;
use models_soup::{
    database::SoupDatabase,
    form::{Audience, FormStatus, SoupForm},
};

const PLANNING: &str = "f0100000-0000-0000-0000-000000000001";

pub(super) fn roadmap() -> SoupItem<()> {
    SoupItem::Database(SoupDatabase {
        id: Uuid::from_u128(0xdb100000_0000_0000_0000_000000000001),
        name: "Roadmap".into(),
        appearance: None,
        owner_id: Owner::from_principal_str(VALID_USER_ID).unwrap(),
        project_id: Some(PLANNING.parse().unwrap()),
        is_hidden_in_drive: false,
        created_at: "2026-02-01T00:00:00Z".parse().unwrap(),
        updated_at: "2026-02-11T00:00:00Z".parse().unwrap(),
        trashed_at: None,
        extra: (),
    })
}

pub(super) fn feature_requests() -> SoupItem<()> {
    SoupItem::Form(SoupForm {
        id: Uuid::from_u128(0xf0000000_0000_0000_0000_000000000001),
        name: "Feature requests".into(),
        description: "Ask for things".into(),
        appearance: None,
        owner_id: Owner::from_principal_str(VALID_USER_ID).unwrap(),
        database_id: Uuid::from_u128(0xdb100000_0000_0000_0000_000000000001),
        table_id: Uuid::from_u128(0x7ab10000_0000_0000_0000_000000000001),
        status: FormStatus::Closed,
        audience: Audience::Public,
        is_hidden_in_drive: false,
        project_id: None,
        created_at: "2026-03-01T00:00:00Z".parse().unwrap(),
        updated_at: "2026-03-11T00:00:00Z".parse().unwrap(),
        trashed_at: None,
        extra: (),
    })
}

#[tokio::test]
async fn drive_reads_databases_and_forms_from_one_soup_page() {
    let harness = harness();
    harness
        .soup_service
        .set_raw_response(vec![feature_requests(), roadmap()]);

    let response = harness
        .execute(
            r#"{ user { soup(input: {initial: {filters: {
                databaseFilter: {literal: {include: true}},
                formFilter: {literal: {include: true}}
            }}}) {
                items {
                    __typename id entityType displayName
                    metadata { ownerId parent { entityType id } createdAt updatedAt deletedAt }
                    ... on GraphqlSoupDatabase {
                        name ownerId ownerType projectId isHiddenInDrive createdAt updatedAt deletedAt
                    }
                    ... on GraphqlSoupForm {
                        name description ownerId databaseId tableId status audience
                        projectId isHiddenInDrive deletedAt
                    }
                }
            } } }"#,
        )
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        async_graphql::value!({ "user": { "soup": { "items": [
            {
                "__typename": "GraphqlSoupForm",
                "id": "f0000000-0000-0000-0000-000000000001",
                "entityType": "FORM",
                "displayName": "Feature requests",
                "metadata": {
                    "ownerId": VALID_USER_ID,
                    "parent": null,
                    "createdAt": "2026-03-01T00:00:00+00:00",
                    "updatedAt": "2026-03-11T00:00:00+00:00",
                    "deletedAt": null
                },
                "name": "Feature requests",
                "description": "Ask for things",
                "ownerId": VALID_USER_ID,
                "databaseId": "db100000-0000-0000-0000-000000000001",
                "tableId": "7ab10000-0000-0000-0000-000000000001",
                "status": "CLOSED",
                "audience": "PUBLIC",
                "projectId": null,
                "isHiddenInDrive": false,
                "deletedAt": null
            },
            {
                "__typename": "GraphqlSoupDatabase",
                "id": "db100000-0000-0000-0000-000000000001",
                "entityType": "DATABASE",
                "displayName": "Roadmap",
                "metadata": {
                    "ownerId": VALID_USER_ID,
                    "parent": { "entityType": "PROJECT", "id": PLANNING },
                    "createdAt": "2026-02-01T00:00:00+00:00",
                    "updatedAt": "2026-02-11T00:00:00+00:00",
                    "deletedAt": null
                },
                "name": "Roadmap",
                "ownerId": VALID_USER_ID,
                "ownerType": "USER",
                "projectId": PLANNING,
                "isHiddenInDrive": false,
                "createdAt": "2026-02-01T00:00:00+00:00",
                "updatedAt": "2026-02-11T00:00:00+00:00",
                "deletedAt": null
            }
        ] } } })
    );
    assert_eq!(harness.raw_soup_calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn include_false_is_rejected_rather_than_read_as_opting_in() {
    let harness = harness();
    let response = harness
        .execute(
            r#"{ user { soup(input: {initial: {filters: {
                databaseFilter: {literal: {include: false}}
            }}}) { items { id } } } }"#,
        )
        .await;

    assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
    assert!(
        response.errors[0].message.contains("must be true"),
        "{:?}",
        response.errors
    );
    assert_eq!(harness.raw_soup_calls.load(Ordering::SeqCst), 0);
}
