use super::*;
use crm_core::import_requests::{ImportMark, ImportRecordKind, ImportRequest};
use crm_core::pipelines::{
    CreatePipeline, ImportRefusal, PipelineCreated, PipelineRepo, import_blueprint,
};
use databases_outbound::pg_cell_store::PgCellStore;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use properties_outbound::properties_pg_repo::PropertiesPgRepo;

const OWNER: &str = "macro|pipeline-owner@macro.com";

async fn seed(pool: &PgPool) -> Uuid {
    let user = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1,$2,$2,$2)",
        user,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1,$1,$2)"#,
        OWNER,
        user
    )
    .execute(pool)
    .await
    .unwrap();
    let team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Sales', $2)",
        team,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();
    team
}

/// A writer that reserved a request before another made its pipeline, and
/// only provisions after that pipeline was removed, does not make it again.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stale_import_writer_does_not_remake_a_removed_pipeline(pool: PgPool) {
    let team = seed(&pool).await;
    let repo = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    );
    let request = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    // Both writers read the same unmade reservation.
    let crm_core::pipelines::Reservation::Reserved(reservation) = repo
        .reserve_import_request(&request, ImportRecordKind::Pipeline)
        .await
        .unwrap()
    else {
        panic!("the request was not reserved");
    };
    let blueprint = || {
        import_blueprint(
            team,
            MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned(),
            CreatePipeline {
                name: "Imported deals".into(),
                record_type: Some(crm_core::pipelines::PipelineRecordType::Company),
                sharing: crm_core::pipelines::PipelineSharing::Team,
            },
            vec!["Open".into()],
            Vec::new(),
            ImportMark {
                request,
                record_id: reservation.record_id,
                completed: true,
                member: None,
            },
        )
    };
    assert_eq!(
        repo.create(&blueprint()).await.unwrap(),
        PipelineCreated::Created
    );
    sqlx::query!(
        "DELETE FROM crm_pipeline_entities WHERE id = $1",
        reservation.record_id
    )
    .execute(&pool)
    .await
    .unwrap();

    let stale = repo.create(&blueprint()).await;

    assert!(
        matches!(
            stale,
            Ok(PipelineCreated::Refused(ImportRefusal::AlreadyMade))
        ),
        "{stale:?}"
    );
    let pipelines = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM crm_pipeline_entities WHERE id = $1"#,
        reservation.record_id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pipelines, 0);
}

/// Provision `request`'s pipeline in `team` and commit it, returning its id.
async fn provision(repo: &PgPipelineRepo<PgCellStore<PropertiesPgRepo>>, team: Uuid) -> Uuid {
    let request = ImportRequest {
        team_id: team,
        id: Uuid::now_v7(),
    };
    let crm_core::pipelines::Reservation::Reserved(reservation) = repo
        .reserve_import_request(&request, ImportRecordKind::Pipeline)
        .await
        .unwrap()
    else {
        panic!("the request was not reserved");
    };
    let blueprint = import_blueprint(
        team,
        MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned(),
        CreatePipeline {
            name: "Imported deals".into(),
            record_type: Some(crm_core::pipelines::PipelineRecordType::Company),
            sharing: crm_core::pipelines::PipelineSharing::Team,
        },
        vec!["Open".into()],
        Vec::new(),
        ImportMark {
            request,
            record_id: reservation.record_id,
            completed: true,
            member: None,
        },
    );
    assert_eq!(
        repo.create(&blueprint).await.unwrap(),
        PipelineCreated::Created
    );
    blueprint.id
}

/// A provisioned pipeline deleted with its team before the read after its
/// commit is a team change.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_provisioned_pipeline_gone_with_its_team_is_a_team_change(pool: PgPool) {
    let team = seed(&pool).await;
    let repo = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    );
    let id = provision(&repo, team).await;
    sqlx::query!("DELETE FROM team WHERE id = $1", team)
        .execute(&pool)
        .await
        .unwrap();

    let read = crm_core::pipelines::provisioned(&repo, team, id).await;

    assert!(
        matches!(
            read,
            Err(crm_core::pipelines::PipelineError::Crm(
                crm_core::model::CrmError::ImportTeamChanged
            ))
        ),
        "{read:?}"
    );
}

/// A provisioned pipeline removed on its own, its team still there, is not
/// found.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_provisioned_pipeline_removed_in_a_live_team_is_not_found(pool: PgPool) {
    let team = seed(&pool).await;
    let repo = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    );
    let id = provision(&repo, team).await;
    sqlx::query!("DELETE FROM crm_pipeline_entities WHERE id = $1", id)
        .execute(&pool)
        .await
        .unwrap();

    let read = crm_core::pipelines::provisioned(&repo, team, id).await;

    assert!(
        matches!(read, Err(crm_core::pipelines::PipelineError::NotFound)),
        "{read:?}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pipeline_reads_team_default_currency_and_defaults_to_usd(pool: PgPool) {
    use crate::companies_repo::CompaniesRepositoryImpl;
    use crm_core::companies_repo::CompaniesRepository;
    use crm_core::model::CrmTeamSettingsPatch;

    let team = seed(&pool).await;
    let repo = PgPipelineRepo::new(
        pool.clone(),
        PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
    );
    let id = provision(&repo, team).await;

    let initial = repo.get_many(&[id]).await.unwrap();
    assert_eq!(initial[0].default_currency, "USD");
    let (_guard, locked_initial) = repo.lock_live_many(&[id]).await.unwrap();
    assert_eq!(locked_initial[0].default_currency, "USD");
    drop(_guard);

    let settings_repo = CompaniesRepositoryImpl::new(pool.clone());
    settings_repo
        .update_team_settings(
            &team,
            &CrmTeamSettingsPatch {
                default_currency: Some("CAD".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let updated = repo.get_many(&[id]).await.unwrap();
    assert_eq!(updated[0].default_currency, "CAD");
    let (_guard, locked_updated) = repo.lock_live_many(&[id]).await.unwrap();
    assert_eq!(locked_updated[0].default_currency, "CAD");
}
