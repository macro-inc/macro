use super::*;
use crm_core::pipelines::{PipelineRecordType, PipelineRepo};
use crm_outbound::pipelines::PgPipelineRepo;
use databases_outbound::pg_cell_store::PgCellStore;
use properties_outbound::properties_pg_repo::PropertiesPgRepo;

const RECORD_OWNER: &str = "macro|record-owner@example.com";
const OTHER_VIEWERS: [&str; 3] = [
    "macro|teammate@example.com",
    "macro|admin@example.com",
    "macro|team-owner@example.com",
];

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("../fixtures/private_previews.sql")
)]
async fn private_previews_omit_every_field_for_other_members_and_team_roles(pool: PgPool) {
    let app = app(pool);
    let mixed = json!({
        "companyIds": ids(&[101, 102, 103, 999]),
        "contactIds": ids(&[1001, 1002, 1003, 1004, 1005, 1006, 9999]),
    });
    let team_only = json!({ "companyIds": ids(&[102]), "contactIds": ids(&[1004]) });
    let mut leaked_to = Vec::new();

    for viewer in OTHER_VIEWERS {
        for caller in [
            Caller::User(viewer),
            Caller::ApiKey(viewer),
            Caller::Internal(Some(viewer)),
        ] {
            let (status, expected) =
                send_as(&app, caller, "/previews", Some(team_only.clone())).await;
            assert_eq!(status, StatusCode::OK);
            assert_eq!(returned(&expected, "companies").len(), 1);
            assert_eq!(returned(&expected, "contacts").len(), 1);

            let (status, actual) = send_as(&app, caller, "/previews", Some(mixed.clone())).await;
            assert_eq!(status, StatusCode::OK);
            // Exact response equality rules out leaking names, domains used
            // for logos, email addresses, timestamps, or survivor identities.
            if actual != expected {
                leaked_to.push(format!("{caller:?}"));
            }
        }
    }

    let (status, owned) = send(&app, RECORD_OWNER, "/previews", Some(mixed)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(returned(&owned, "companies").len(), 3);
    assert_eq!(returned(&owned, "contacts").len(), 5);
    let company = owned["companies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|preview| preview["id"] == ids(&[101])[0].to_string())
        .unwrap();
    assert_eq!(company["name"], "[dev-verify] Private company");
    assert_eq!(company["primaryDomain"], "private.example.com");
    assert!(
        leaked_to.is_empty(),
        "private metadata reached {leaked_to:?}"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures("../fixtures/private_previews.sql")
)]
async fn private_previews_pipeline_names_do_not_override_record_access(pool: PgPool) {
    let repo = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    );
    let mut leaked_to = Vec::new();
    for viewer in OTHER_VIEWERS {
        for (kind, requested, allowed) in [
            (PipelineRecordType::Company, ids(&[101, 102]), ids(&[102])),
            (
                PipelineRecordType::Contact,
                ids(&[1001, 1002, 1003, 1004, 1006]),
                ids(&[1004]),
            ),
        ] {
            let expected = repo.record_names(kind, viewer, &allowed).await.unwrap();
            assert_eq!(expected.len(), 1);
            let actual = repo.record_names(kind, viewer, &requested).await.unwrap();
            if serde_json::to_value(actual).unwrap() != serde_json::to_value(expected).unwrap() {
                leaked_to.push(format!("{viewer} {kind:?}"));
            }
        }
    }
    assert!(
        leaked_to.is_empty(),
        "private metadata reached {leaked_to:?}"
    );

    for enabled in [true, false] {
        sqlx::query!(
            "UPDATE team_user SET crm_access = $1 WHERE user_id = $2",
            enabled,
            RECORD_OWNER,
        )
        .execute(&pool)
        .await
        .unwrap();
        let companies = repo
            .record_names(PipelineRecordType::Company, RECORD_OWNER, &ids(&[101, 102]))
            .await
            .unwrap();
        let contacts = repo
            .record_names(
                PipelineRecordType::Contact,
                RECORD_OWNER,
                &ids(&[1001, 1002, 1003, 1004, 1006]),
            )
            .await
            .unwrap();
        // The historical pipeline exception still names Team records for a
        // CRM-denied member, but cannot authorize a private record preview.
        assert_eq!(companies.len(), if enabled { 2 } else { 1 });
        assert_eq!(contacts.len(), if enabled { 4 } else { 1 });
    }
}
