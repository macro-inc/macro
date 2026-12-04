use macro_db_migrator::MACRO_DB_MIGRATIONS;
use serde_json::json;

use super::*;
use crate::domain::models::ActionPolicyError;
use crate::domain::ports::ScheduledActionRepo;
use crate::domain::templates::{TemplateVariable, VariableFill};
use crate::outbound::pg_scheduled_action_repo::test::{
    USER_A, USER_B, insert_user, sample_action, test_repo, user_owner,
};

fn snapshot(
    action: &crate::domain::models::ScheduledAction,
    description: &str,
) -> TemplateSnapshot {
    TemplateSnapshot {
        action_id: action.id.expect("created action has an id"),
        name: action.name.clone(),
        description: description.into(),
        trigger: action.trigger.clone(),
        task: json!({"model": "model", "prompt": "summarize", "user_prompt": "summarize"}),
        variables: vec![TemplateVariable::Item {
            id: "channel-1".into(),
            block_name: "channel".into(),
            label: "customer-success".into(),
            fill: VariableFill::Shared,
        }],
        appearance: action.appearance.clone(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn resharing_replaces_the_snapshot_and_counts_activations(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool);
    let source = actions
        .create_action(sample_action(user_owner(USER_A), "digest"), None, None)
        .await
        .unwrap();
    let id = source.id.unwrap();

    let first = templates
        .upsert_template(snapshot(&source, "first"))
        .await
        .unwrap()
        .template;
    assert_eq!(first.author, user_owner(USER_A));
    assert_eq!(first.active_count, 0);

    let mut activated = sample_action(user_owner(USER_B), "my digest");
    activated.template_id = Some(id);
    let activated = actions.create_action(activated, None, None).await.unwrap();
    assert_eq!(activated.template_id, Some(id));
    let reread = actions
        .get_action(&activated.id.unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(reread.template_id, Some(id));

    let second = templates
        .upsert_template(snapshot(&source, "second"))
        .await
        .unwrap()
        .template;
    assert_eq!(second.description, "second");
    assert_eq!(second.created_at, first.created_at);
    assert_eq!(second.active_count, 1);
    assert_eq!(second.variables, first.variables);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stopping_or_deleting_the_source_removes_the_template_only(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool);
    let source = actions
        .create_action(sample_action(user_owner(USER_A), "digest"), None, None)
        .await
        .unwrap();
    let id = source.id.unwrap();
    templates
        .upsert_template(snapshot(&source, "shared"))
        .await
        .unwrap();
    let mut activated = sample_action(user_owner(USER_B), "my digest");
    activated.template_id = Some(id);
    let activated = actions.create_action(activated, None, None).await.unwrap();

    templates.delete_template(&id).await.unwrap();
    templates.delete_template(&id).await.unwrap();
    assert!(templates.get_template(&id).await.unwrap().is_none());

    templates
        .upsert_template(snapshot(&source, "shared again"))
        .await
        .unwrap();
    actions.delete_action(&id).await.unwrap();
    assert!(templates.get_template(&id).await.unwrap().is_none());
    let kept = actions
        .get_action(&activated.id.unwrap())
        .await
        .unwrap()
        .expect("activated routines outlive their template");
    assert_eq!(kept.template_id, Some(id));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_changed_snapshot_gets_a_new_version_and_each_version_is_kept(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool);
    let source = actions
        .create_action(sample_action(user_owner(USER_A), "digest"), None, None)
        .await
        .unwrap();
    let id = source.id.unwrap();

    let first = templates
        .upsert_template(snapshot(&source, "first"))
        .await
        .unwrap();
    assert_eq!(first.template.version, 1);
    assert!(!first.version_changed, "a first share is not an update");

    let identical = templates
        .upsert_template(snapshot(&source, "first"))
        .await
        .unwrap();
    assert_eq!(identical.template.version, 1);
    assert!(!identical.version_changed);

    let mut looks = snapshot(&source, "first");
    looks.appearance = model_entity::EntityAppearance {
        icon: None,
        color: Some(model_entity::AppearanceColor::Green),
    };
    looks.variables = vec![];
    let looks = templates.upsert_template(looks).await.unwrap();
    assert_eq!(looks.template.version, 1, "variables and appearance alone");
    assert!(!looks.version_changed);

    let described = templates
        .upsert_template(snapshot(&source, "second"))
        .await
        .unwrap();
    assert_eq!(described.template.version, 2);
    assert!(described.version_changed);

    let mut worked = snapshot(&source, "second");
    worked.task =
        json!({"model": "model", "prompt": "summarize more", "user_prompt": "summarize more"});
    let worked = templates.upsert_template(worked).await.unwrap();
    assert_eq!(worked.template.version, 3);
    assert!(worked.version_changed);

    let mut renamed = snapshot(&source, "second");
    renamed.name = "weekly digest".into();
    renamed.task = worked.template.task.clone();
    let renamed = templates.upsert_template(renamed).await.unwrap();
    assert_eq!(renamed.template.version, 4);

    let v1 = templates
        .get_template_version(&id, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v1.version, 1);
    assert_eq!(v1.description, "first");
    assert_eq!(v1.task, first.template.task);
    assert_eq!(v1.created_at, first.template.created_at);
    assert_eq!(
        v1.appearance, renamed.template.appearance,
        "variables and appearance are the current ones"
    );
    let v3 = templates
        .get_template_version(&id, 3)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v3.description, "second");
    assert_eq!(v3.task, worked.template.task);
    assert_eq!(v3.name, "digest");
    assert!(
        templates
            .get_template_version(&id, 5)
            .await
            .unwrap()
            .is_none()
    );

    templates.delete_template(&id).await.unwrap();
    assert!(
        templates
            .get_template_version(&id, 1)
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_template_shared_before_history_keeps_its_version_on_the_next_republish(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool.clone());
    let source = actions
        .create_action(sample_action(user_owner(USER_A), "digest"), None, None)
        .await
        .unwrap();
    let id = source.id.unwrap();
    templates
        .upsert_template(snapshot(&source, "first"))
        .await
        .unwrap();
    sqlx::query!(
        "DELETE FROM scheduled_action_template_version WHERE action_id = $1",
        id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        templates
            .get_template_version(&id, 1)
            .await
            .unwrap()
            .is_none()
    );

    templates
        .upsert_template(snapshot(&source, "second"))
        .await
        .unwrap();

    let v1 = templates
        .get_template_version(&id, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v1.description, "first");
    let v2 = templates
        .get_template_version(&id, 2)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v2.description, "second");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn derived_routines_are_the_templates_own_oldest_first_and_bounded(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    insert_user(&pool, USER_B).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool);
    let source = actions
        .create_action(sample_action(user_owner(USER_A), "digest"), None, None)
        .await
        .unwrap();
    let id = source.id.unwrap();
    let other = actions
        .create_action(sample_action(user_owner(USER_A), "other"), None, None)
        .await
        .unwrap();
    let mut derived = Vec::new();
    for name in ["first copy", "second copy"] {
        let mut copy = sample_action(user_owner(USER_B), name);
        copy.template_id = Some(id);
        derived.push(actions.create_action(copy, None, None).await.unwrap());
    }
    let mut elsewhere = sample_action(user_owner(USER_B), "copy of other");
    elsewhere.template_id = other.id;
    actions.create_action(elsewhere, None, None).await.unwrap();
    actions
        .create_action(sample_action(user_owner(USER_B), "plain"), None, None)
        .await
        .unwrap();

    let found = templates.derived_routines(&id, 10).await.unwrap();
    assert_eq!(
        found,
        derived
            .iter()
            .map(|action| DerivedRoutine {
                id: action.id.unwrap(),
                name: action.name.clone(),
                owner: user_owner(USER_B),
            })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        templates.derived_routines(&id, 1).await.unwrap(),
        found[..1]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn accepted_and_ignored_versions_only_move_forward(pool: PgPool) {
    insert_user(&pool, USER_B).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool);
    let routine = actions
        .create_action(sample_action(user_owner(USER_B), "copy"), None, None)
        .await
        .unwrap();
    let id = routine.id.unwrap();
    assert_eq!(
        templates.template_versions(&id).await.unwrap(),
        TemplateVersions::default()
    );
    assert_eq!(
        templates.template_versions(&Uuid::nil()).await.unwrap(),
        TemplateVersions::default()
    );

    actions.accept_template_version(&id, 3).await.unwrap();
    actions.accept_template_version(&id, 2).await.unwrap();
    templates.ignore_version(&id, 5).await.unwrap();
    templates.ignore_version(&id, 4).await.unwrap();

    assert_eq!(
        templates.template_versions(&id).await.unwrap(),
        TemplateVersions {
            accepted: Some(3),
            ignored: Some(5),
        }
    );
    let reread = actions.get_action(&id).await.unwrap().unwrap();
    assert_eq!(reread.updated_at, routine.updated_at, "not an edit");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_routine_and_its_template_version_are_written_together(pool: PgPool) {
    insert_user(&pool, USER_B).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool);
    let routine = actions
        .create_action(sample_action(user_owner(USER_B), "copy"), None, Some(2))
        .await
        .unwrap();
    let id = routine.id.unwrap();
    assert_eq!(
        templates.template_versions(&id).await.unwrap(),
        TemplateVersions {
            accepted: Some(2),
            ignored: None,
        }
    );

    // A stale edit is refused whole: neither its configuration nor the
    // version it accepts is stored.
    let mut stale = routine.clone();
    stale.name = "stale".into();
    let error = actions
        .update_action(stale, None, None, Some(4))
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref(),
        Some(ActionPolicyError::UpdateConflict)
    ));
    assert_eq!(actions.get_action(&id).await.unwrap().unwrap().name, "copy");
    assert_eq!(
        templates.template_versions(&id).await.unwrap().accepted,
        Some(2)
    );

    let mut edit = routine.clone();
    edit.configuration_revision = routine.configuration_revision.next().unwrap();
    edit.name = "accepted".into();
    let updated = actions
        .update_action(edit.clone(), None, None, Some(4))
        .await
        .unwrap();
    assert_eq!(updated.name, "accepted");
    assert_eq!(
        templates.template_versions(&id).await.unwrap().accepted,
        Some(4)
    );

    // An edit accepting nothing, or an older version, keeps the stored one.
    edit.configuration_revision = updated.configuration_revision.next().unwrap();
    edit.name = "edited".into();
    let edited = actions
        .update_action(edit.clone(), None, None, None)
        .await
        .unwrap();
    edit.configuration_revision = edited.configuration_revision.next().unwrap();
    actions
        .update_action(edit, None, None, Some(3))
        .await
        .unwrap();
    assert_eq!(
        templates.template_versions(&id).await.unwrap().accepted,
        Some(4)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sharing_again_continues_from_the_latest_kept_version(pool: PgPool) {
    insert_user(&pool, USER_A).await;
    let actions = test_repo(pool.clone());
    let templates = PgRoutineTemplateRepo::new(pool.clone());
    let source = actions
        .create_action(sample_action(user_owner(USER_A), "digest"), None, None)
        .await
        .unwrap();
    let id = source.id.unwrap();
    for description in ["first", "second", "third"] {
        templates
            .upsert_template(snapshot(&source, description))
            .await
            .unwrap();
    }

    templates.delete_template(&id).await.unwrap();
    let same = templates
        .upsert_template(snapshot(&source, "third"))
        .await
        .unwrap();
    assert_eq!(
        same.template.version, 3,
        "the same snapshot keeps its version"
    );
    assert!(!same.version_changed);

    templates.delete_template(&id).await.unwrap();
    let changed = templates
        .upsert_template(snapshot(&source, "fourth"))
        .await
        .unwrap();
    assert_eq!(changed.template.version, 4);
    assert!(changed.version_changed);
    let v1 = templates
        .get_template_version(&id, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v1.description, "first");
    let v4 = templates
        .get_template_version(&id, 4)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v4.description, "fourth");

    actions.delete_action(&id).await.unwrap();
    let kept = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM scheduled_action_template_version WHERE action_id = $1"#,
        id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, 0, "removed with the source routine");
}
