use super::*;
use activity_core::ports::ActivityRepo;
use activity_outbound::pg_activity_repo::PgActivityRepo;
use entity_access_outbound::PgAccessRepository;
use project_core::history::InitiativeHistory;
use std::sync::Arc;
use {
    activity_core::Action, activity_core::Activity, activity_core::Actor,
    activity_core::DomainActivity, activity_core::EntityType, activity_core::InitiativeTaskChange,
};
use {
    entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService,
    entity_access_core::service::EntityAccessServiceImpl,
};

/// The project-side row the properties domain records when a task's Project
/// property names the project.
struct TaskAdded {
    project_id: String,
    task_id: String,
}

impl DomainActivity for TaskAdded {
    const ENTITY_TYPE: EntityType = EntityType::Initiative;
    fn entity_id(&self) -> &str {
        &self.project_id
    }
    fn into_action(self) -> Action {
        Action::TaskAdded(InitiativeTaskChange {
            task_id: self.task_id,
        })
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn project_history_filters_task_events_until_task_access_is_granted(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;
    let task_id = Uuid::now_v7().to_string();
    insert_document(&pool, &task_id, OWNER, true).await?;
    let repo = repo(pool.clone());
    let created = repo
        .create(
            create_args(OWNER, "Shared project", &[MEMBER]),
            share_off(),
            TeamShareCreation::Unshared,
        )
        .await?;
    let rows = vec![Activity::from_domain(
        Uuid::now_v7(),
        2,
        Actor::new_from_user(user(OWNER)),
        None,
        TaskAdded {
            project_id: created.id.to_string(),
            task_id: task_id.clone(),
        },
        chrono::Utc::now(),
    )];
    let activity_repo = PgActivityRepo::new(pool.clone());
    activity_repo.insert_activities(&rows).await?;
    let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let receipt = access
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &user(MEMBER),
            None,
            &created.id.to_string(),
            EntityType::Initiative,
        )
        .await?;
    let history = InitiativeHistory::new(
        activity_repo,
        access,
        Arc::new(activity_core::property_visibility::NoActivityPropertyVisibility),
    );
    let hidden = history.read(receipt.clone(), None, 50).await?;
    assert!(hidden.records.is_empty());

    entity_access_db_utils::upsert_user_entity_access_bulk(
        &mut *pool.acquire().await?,
        &[user(MEMBER)],
        &Uuid::parse_str(&task_id)?,
        EntityType::Document,
        AccessLevel::View,
    )
    .await?;
    let visible = history.read(receipt, None, 50).await?;
    assert_eq!(visible.records.len(), 1);
    assert_eq!(visible.records[0].action, "task_added");
    assert_eq!(
        visible.records[0].action_payload.as_ref().unwrap()["task_id"],
        task_id
    );
    Ok(())
}

mod property_history {
    use activity_core::ports::ActivityFeedPage;
    use activity_core::ports::EntityActivityReads;
    use activity_core::property_visibility::{
        ActivityPropertyVisibility, PropertyVisibilityFuture,
    };
    use activity_core::{Action, ActivityRecord, EntityType, RecordedAction};
    use activity_core::{Actor, PropertyChange};
    use chrono::{DateTime, Utc};
    use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};
    use macro_user_id::user_id::MacroUserIdStr;
    use model_owner::Owner;
    use project_core::history::{InitiativeActivityCursor, InitiativeHistory};
    use std::{num::NonZeroU32, sync::Arc};
    use uuid::Uuid;

    const OWNER: &str = "macro|owner@example.com";

    struct History;
    impl EntityActivityReads for History {
        type Err = std::io::Error;
        async fn entity_feed(
            &self,
            entity_type: EntityType,
            entity_id: &str,
            cursor: Option<(DateTime<Utc>, Uuid)>,
            _: NonZeroU32,
        ) -> Result<ActivityFeedPage, Self::Err> {
            Ok(ActivityFeedPage {
                records: [101, 102]
                    .map(|property| ActivityRecord {
                        id: Uuid::from_u128(property),
                        actor: Actor::new_from_user(MacroUserIdStr::parse_from_str(OWNER).unwrap()),
                        subject_id: OWNER.into(),
                        entity_type,
                        entity_id: entity_id.into(),
                        action: RecordedAction::Known(Action::PropertyChanged(PropertyChange {
                            property: Uuid::from_u128(property).to_string(),
                            from: Some(serde_json::json!("old text")),
                            to: Some(serde_json::json!("new text")),
                        })),
                        occurred_at: Utc::now(),
                        agent_correlation_id: None,
                        agent_verb: None,
                    })
                    .into(),
                next: cursor,
            })
        }
    }

    struct Definitions;
    impl ActivityPropertyVisibility for Definitions {
        fn visible_properties<'a>(
            &'a self,
            viewer: Option<&'a Owner>,
            ids: &'a [Uuid],
        ) -> PropertyVisibilityFuture<'a> {
            Box::pin(async move {
                let owner = matches!(viewer, Some(Owner::User(user)) if user.as_ref() == OWNER);
                Ok(ids
                    .iter()
                    .copied()
                    .filter(|id| owner || *id == Uuid::from_u128(102))
                    .collect())
            })
        }
    }

    #[tokio::test]
    async fn project_history_keeps_only_readable_property_values() {
        let history = InitiativeHistory::new(
            History,
            Arc::new(entity_access_core::ports::NoOpEntityAccessService),
            Arc::new(Definitions),
        );
        for (viewer, expected) in [(OWNER, 2), ("macro|teammate@example.com", 1)] {
            let receipt =
                EntityAccessReceipt::<ViewAccessLevel>::dangerously_assert_authenticated_user(
                    MacroUserIdStr::parse_from_str(viewer).unwrap(),
                    "project",
                    EntityType::Initiative,
                );
            let cursor = InitiativeActivityCursor {
                occurred_at: Utc::now(),
                id: Uuid::from_u128(9),
            };
            let page = history
                .read(receipt, Some(cursor.clone()), 100)
                .await
                .unwrap();
            assert_eq!(page.records.len(), expected);
            assert_eq!(page.next_cursor.unwrap(), cursor);
            for row in &page.records {
                assert_eq!(row.action_payload.as_ref().unwrap()["to"], "new text");
            }
            if expected == 1 {
                assert_eq!(page.records[0].id, Uuid::from_u128(102));
            }
        }
    }
}
