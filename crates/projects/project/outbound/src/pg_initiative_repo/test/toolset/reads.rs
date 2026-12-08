use super::*;
use project_inbound::toolset::{ListInitiatives, ReadInitiative};
use {entity_access_core::models::EntityPermission, entity_access_core::models::EntityType};

#[derive(Debug)]
struct VisibleResources {
    hidden_task: String,
    task_reads: Arc<std::sync::atomic::AtomicUsize>,
    /// Membership comes from the tasks' Project property rows in this pool.
    pool: PgPool,
}

impl InitiativeResources for VisibleResources {
    fn initial_property_values(
        &self,
        _: MacroUserIdStr<'static>,
        _: InitiativeId,
        _: Vec<uuid::Uuid>,
    ) -> ResourceFuture<
        '_,
        HashMap<uuid::Uuid, properties_types::service::property_value::PropertyValue>,
    > {
        panic!("unexpected import property verification")
    }
    fn initialize(&self, _: InitiativeId) -> ResourceFuture<'_, ()> {
        panic!("read-only fixture")
    }
    fn set_initial_properties(
        &self,
        _: MacroUserIdStr<'static>,
        _: InitiativeId,
        _: Vec<project_core::models::InitialPropertyValue>,
    ) -> ResourceFuture<'_, ()> {
        panic!("read-only fixture")
    }
    fn purge(&self, _: EntityAccessReceipt<EditAccessLevel>) -> ResourceFuture<'_, ()> {
        panic!("read-only fixture")
    }
    fn audience(
        &self,
        _id: InitiativeId,
    ) -> ResourceFuture<'_, Vec<macro_user_id::user_id::MacroUserIdStr<'static>>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn project_tasks(&self, id: InitiativeId) -> ResourceFuture<'_, Vec<String>> {
        use system_properties_core::service::SystemPropertiesService;
        let properties = system_properties_core::service::SystemPropertiesServiceImpl::new(
            system_properties_outbound::pgpool::PgSystemPropertiesRepository::new(
                self.pool.clone(),
            ),
        );
        Box::pin(async move {
            Ok(properties
                .project_task_ids(id.as_uuid(), None)
                .await
                .expect("project tasks"))
        })
    }
    fn view(
        &self,
        auth: EntityAccessAuth,
        entity: Entity,
    ) -> ResourceFuture<'_, Option<EntityAccessReceipt<ViewAccessLevel>>> {
        Box::pin(async move {
            if entity.entity_type == EntityType::Document {
                self.task_reads
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            if entity.entity_id == self.hidden_task {
                return Ok(None);
            }
            Ok(Some(EntityAccessReceipt::try_new(
                auth,
                entity,
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                },
            )?))
        })
    }
    fn properties(
        &self,
        _: Vec<EntityAccessReceipt<ViewAccessLevel>>,
    ) -> ResourceFuture<'_, HashMap<String, InitiativePropertySnapshot>> {
        Box::pin(async { Ok(HashMap::new()) })
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn tool_cursors_enumerate_projects_and_more_than_two_hundred_visible_tasks(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    let repo = repo(pool.clone());
    let mut projects = Vec::new();
    for name in ["Launch one", "Launch two"] {
        projects.push(
            repo.create(
                create_args(OWNER, name, &[]),
                share_off(),
                TeamShareCreation::Unshared,
            )
            .await?,
        );
    }
    let mut task_ids = Vec::new();
    for _ in 0..202 {
        let id = Uuid::now_v7().to_string();
        insert_document(&pool, &id, OWNER, true).await?;
        task_ids.push(id);
    }
    for task_id in &task_ids {
        set_project(&pool, task_id, projects[0].id).await?;
    }
    let hidden_task = task_ids.remove(100);
    let task_reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let context = context_with_resources(
        pool.clone(),
        Arc::new(Events::default()),
        Arc::new(VisibleResources {
            hidden_task: hidden_task.clone(),
            task_reads: task_reads.clone(),
            pool,
        }),
    );
    let mut list: ListInitiatives =
        serde_json::from_value(serde_json::json!({"query": "Launch", "limit": 1}))?;
    let mut listed = Vec::new();
    loop {
        let page = list
            .call(
                ServiceContext(context.clone()),
                RequestContext::new(user(OWNER)),
            )
            .await
            .map_err(|error| error.internal_error)?;
        assert_eq!(page.projects.len(), 1);
        assert_eq!(page.truncated, page.next_cursor.is_some());
        listed.extend(
            page.projects
                .into_iter()
                .map(|project| project.initiative_id),
        );
        list.cursor = page.next_cursor;
        if list.cursor.is_none() {
            break;
        }
        assert!(listed.len() < 3, "collection cursor must advance");
    }
    listed.sort();
    let mut expected: Vec<_> = projects
        .iter()
        .map(|project| project.id.as_uuid())
        .collect();
    expected.sort();
    assert_eq!(listed, expected);

    task_reads.store(0, std::sync::atomic::Ordering::SeqCst);
    let mut read = ReadInitiative {
        initiative_id: projects[0].id.as_uuid(),
        task_cursor: None,
        task_limit: Some(100),
    };
    let mut found = Vec::new();
    let mut page_count = 0;
    loop {
        let page = read
            .call(
                ServiceContext(context.clone()),
                RequestContext::new(user(OWNER)),
            )
            .await
            .map_err(|error| error.internal_error)?;
        assert_eq!(page.project.task_count, 201);
        assert!(page.project.task_ids.len() <= 100);
        assert!(!page.project.task_ids.contains(&hidden_task));
        assert_eq!(
            page.project.tasks_truncated,
            page.next_task_cursor.is_some()
        );
        found.extend(page.project.task_ids);
        page_count += 1;
        read.task_cursor = page.next_task_cursor;
        if read.task_cursor.is_none() {
            break;
        }
        assert!(page_count < 4, "task cursor must advance");
    }
    assert_eq!(page_count, 3);
    assert_eq!(
        task_reads.load(std::sync::atomic::Ordering::SeqCst),
        202 * page_count,
        "each tool read should perform one task visibility scan"
    );
    task_ids.sort();
    assert_eq!(found, task_ids);
    Ok(())
}
