use super::*;
use crate::domain::StarterTask;
use entity_templates::dates::TemplateDate;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;

#[derive(Default)]
struct Memory {
    snapshot: Mutex<Option<Snapshot>>,
    projects: Mutex<Vec<Uuid>>,
    tasks: Mutex<Vec<Vec<Uuid>>>,
    fail_task: Mutex<bool>,
    fail_project: Mutex<bool>,
    referenced: Mutex<Option<TaskTemplateConfiguration>>,
    fail_lookup: Mutex<bool>,
    attributions: Mutex<Vec<Attribution>>,
}

impl Repository for Memory {
    type Err = std::io::Error;
    type Lease = ();
    async fn acquire(&self, _creation_id: Uuid) -> Result<(), Self::Err> {
        Ok(())
    }
    async fn find(&self, creation_id: Uuid) -> Result<Option<Snapshot>, Self::Err> {
        Ok(self
            .snapshot
            .lock()
            .unwrap()
            .as_ref()
            .filter(|s| s.request.creation_id == creation_id)
            .cloned())
    }

    async fn admit(&self, proposed: Snapshot) -> Result<Snapshot, Self::Err> {
        let mut stored = self.snapshot.lock().unwrap();
        Ok(stored.get_or_insert(proposed).clone())
    }

    async fn record_project(&self, id: Uuid) -> Result<(), Self::Err> {
        self.snapshot
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .project_created = true;
        assert_eq!(
            self.snapshot
                .lock()
                .unwrap()
                .as_ref()
                .unwrap()
                .request
                .creation_id,
            id
        );
        Ok(())
    }

    async fn record_tasks(&self, _creation_id: Uuid, completed: &[Uuid]) -> Result<(), Self::Err> {
        let mut stored = self.snapshot.lock().unwrap();
        stored
            .as_mut()
            .unwrap()
            .completed_tasks
            .extend_from_slice(completed);
        Ok(())
    }
}

impl TaskConfigurations for Memory {
    type Err = std::io::Error;

    async fn resolve(
        &self,
        _user: &str,
        _id: Uuid,
    ) -> Result<Option<TaskTemplateConfiguration>, Self::Err> {
        if *self.fail_lookup.lock().unwrap() {
            return Err(std::io::Error::other("lookup unavailable"));
        }
        Ok(self.referenced.lock().unwrap().clone())
    }
}

impl Entities for Memory {
    type Err = std::io::Error;

    async fn create_project(
        &self,
        project: &PreparedProject,
        attribution: &Attribution,
    ) -> Result<(), Self::Err> {
        self.attributions.lock().unwrap().push(attribution.clone());
        self.projects.lock().unwrap().push(project.id);
        if *self.fail_project.lock().unwrap() {
            Err(std::io::Error::other("project unavailable"))
        } else {
            Ok(())
        }
    }

    async fn create_tasks(
        &self,
        tasks: &[PreparedTask],
        attribution: &Attribution,
    ) -> Result<Vec<Uuid>, Self::Err> {
        self.attributions.lock().unwrap().push(attribution.clone());
        self.tasks
            .lock()
            .unwrap()
            .push(tasks.iter().map(|task| task.id).collect());
        if *self.fail_task.lock().unwrap() {
            Ok(tasks.iter().skip(1).map(|task| task.id).collect())
        } else {
            Ok(tasks.iter().map(|task| task.id).collect())
        }
    }
}

fn template() -> ProjectTemplate {
    ProjectTemplate {
        id: Uuid::now_v7(),
        user_id: Some("owner".into()),
        team_id: None,
        creator_id: Some("owner".into()),
        name: "Template".into(),
        revision: 1,
        configuration: ProjectTemplateConfiguration {
            title: Some("Default project".into()),
            share_with_team: Some(false),
            dates: None,
            property_ids: vec![],
            defaults: vec![],
            description_markdown: "Description".into(),
            starter_tasks: vec![StarterTask {
                task_template_id: None,
                configuration: TaskTemplateConfiguration {
                    title: Some("First".into()),
                    share_with_team: None,
                    dates: None,
                    property_ids: vec![],
                    defaults: vec![],
                    description_markdown: String::new(),
                },
                assignee: StarterAssignee::Unassigned,
            }],
        },
        created_at: Utc::now(),
        updated_at: Utc::now(),
        can_manage: true,
    }
}

fn request(template: &ProjectTemplate) -> ApplyRequest {
    ApplyRequest {
        creation_id: Uuid::now_v7(),
        template_id: template.id,
        revision: template.revision,
        project: CreateInitiativeRequest::default(),
        time_zone: "America/New_York".into(),
        cleared_property_ids: vec![],
    }
}

#[tokio::test]
async fn partial_retry_keeps_ids_and_rejects_identity_reuse() {
    let memory = Memory::default();
    *memory.fail_task.lock().unwrap() = true;
    let template = template();
    let request = request(&template);
    let service = Service::new(&memory, &memory, &memory);
    let attribution = Attribution::direct(activity::Actor::new_from_user(
        MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
    ));

    assert!(matches!(
        service.resume("owner", request.clone(), &attribution).await,
        Err(Error::NotAdmitted)
    ));
    let first = service
        .apply("owner", &template, request.clone(), &attribution)
        .await
        .unwrap();
    assert_eq!(first.state, ApplyState::PartialFailure);
    assert_eq!(first.completed_tasks, 0);
    assert_eq!(first.total_tasks, 1);
    let first_id = first.project_id;
    let task_id = memory.snapshot.lock().unwrap().as_ref().unwrap().tasks[0].id;
    assert_eq!(first_id.get_version_num(), 7);
    assert_eq!(task_id.get_version_num(), 7);

    *memory.fail_task.lock().unwrap() = false;
    let completed = service
        .resume("owner", request.clone(), &attribution)
        .await
        .unwrap();
    assert_eq!(completed.state, ApplyState::Complete);
    assert_eq!(completed.template_revision, template.revision);
    assert_eq!(completed.project_id, first_id);
    assert_eq!(memory.projects.lock().unwrap().as_slice(), &[first_id]);
    assert_eq!(
        memory.tasks.lock().unwrap().as_slice(),
        &[vec![task_id], vec![task_id]]
    );

    assert!(matches!(
        service.resume("other", request.clone(), &attribution).await,
        Err(Error::Conflict)
    ));
    let mut changed = request;
    changed.project.name = "different".into();
    assert!(matches!(
        service.resume("owner", changed, &attribution).await,
        Err(Error::Conflict)
    ));
}

#[tokio::test]
async fn calendar_offsets_use_project_start_across_dst() {
    let memory = Memory::default();
    let mut template = template();
    template.configuration.dates = Some(TemplateDates {
        start: Some(TemplateDate::Fixed {
            date: NaiveDate::from_ymd_opt(2025, 3, 8).unwrap(),
        }),
        due: None,
    });
    template.configuration.starter_tasks[0].configuration.dates = Some(TemplateDates {
        start: Some(TemplateDate::Relative { days: 2 }),
        due: Some(TemplateDate::Relative { days: 1 }),
    });
    let service = Service::new(&memory, &memory, &memory);
    let result = service
        .apply(
            "owner",
            &template,
            request(&template),
            &Attribution::direct(activity::Actor::new_from_user(
                MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
            )),
        )
        .await
        .unwrap();
    assert_eq!(result.state, ApplyState::Complete);
    let stored = memory.snapshot.lock().unwrap();
    let snapshot = stored.as_ref().unwrap();
    assert_eq!(
        snapshot.project.start,
        Some(NaiveDate::from_ymd_opt(2025, 3, 8).unwrap())
    );
    assert_eq!(
        snapshot.tasks[0].start,
        Some(NaiveDate::from_ymd_opt(2025, 3, 10).unwrap())
    );
    assert_eq!(
        snapshot.tasks[0].due,
        Some(NaiveDate::from_ymd_opt(2025, 3, 9).unwrap())
    );
    assert_eq!(snapshot.project.input.name, "Default project");
}

#[tokio::test]
async fn accessible_reference_is_frozen_and_lookup_failure_does_not_use_fallback() {
    let memory = Memory::default();
    let mut template = template();
    template.configuration.starter_tasks[0].task_template_id = Some(Uuid::now_v7());
    let input = request(&template);
    let attribution = Attribution::direct(activity::Actor::new_from_user(
        MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
    ));
    *memory.fail_lookup.lock().unwrap() = true;
    let service = Service::new(&memory, &memory, &memory);
    assert!(matches!(
        service
            .apply("owner", &template, input.clone(), &attribution)
            .await,
        Err(Error::Port(_))
    ));
    assert!(memory.snapshot.lock().unwrap().is_none());
    *memory.fail_lookup.lock().unwrap() = false;
    let mut referenced = template.configuration.starter_tasks[0]
        .configuration
        .clone();
    referenced.title = Some("Accessible".into());
    *memory.referenced.lock().unwrap() = Some(referenced);
    *memory.fail_task.lock().unwrap() = true;
    let first = service
        .apply("owner", &template, input.clone(), &attribution)
        .await
        .unwrap();
    assert_eq!(first.state, ApplyState::PartialFailure);
    assert_eq!(
        memory.snapshot.lock().unwrap().as_ref().unwrap().tasks[0]
            .configuration
            .title
            .as_deref(),
        Some("Accessible")
    );
    *memory.referenced.lock().unwrap() = None;
    *memory.fail_lookup.lock().unwrap() = true;
    *memory.fail_task.lock().unwrap() = false;
    let last = service
        .apply("owner", &template, input, &attribution)
        .await
        .unwrap();
    assert_eq!(last.state, ApplyState::Complete);
    assert!(
        memory
            .attributions
            .lock()
            .unwrap()
            .iter()
            .all(|value| value == &attribution)
    );
}

#[tokio::test]
async fn invalid_zone_and_starter_limit_never_admit_a_plan() {
    let memory = Memory::default();
    let mut template = template();
    let service = Service::new(&memory, &memory, &memory);
    let attribution = Attribution::direct(activity::Actor::new_from_user(
        MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
    ));
    let mut input = request(&template);
    input.time_zone = "not/a-zone".into();
    assert!(matches!(
        service.apply("owner", &template, input, &attribution).await,
        Err(Error::Invalid)
    ));
    template.configuration.starter_tasks =
        vec![template.configuration.starter_tasks[0].clone(); 101];
    assert!(matches!(
        service
            .apply("owner", &template, request(&template), &attribution)
            .await,
        Err(Error::Invalid)
    ));
    assert!(memory.snapshot.lock().unwrap().is_none());
}

#[tokio::test]
async fn project_failure_reports_partial_and_reuses_admitted_plan() {
    let memory = Memory::default();
    *memory.fail_project.lock().unwrap() = true;
    let template = template();
    let input = request(&template);
    let attribution = Attribution::direct(activity::Actor::new_from_user(
        MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
    ));
    let service = Service::new(&memory, &memory, &memory);
    let first = service
        .apply("owner", &template, input.clone(), &attribution)
        .await
        .unwrap();
    assert_eq!(first.state, ApplyState::PartialFailure);
    assert!(memory.tasks.lock().unwrap().is_empty());
    *memory.fail_project.lock().unwrap() = false;
    let last = service
        .apply("owner", &template, input, &attribution)
        .await
        .unwrap();
    assert_eq!(last.state, ApplyState::Complete);
    assert_eq!(last.project_id, first.project_id);
    assert_eq!(
        memory.projects.lock().unwrap().as_slice(),
        &[first.project_id, first.project_id]
    );
}

#[tokio::test]
async fn starter_progress_is_recorded_in_bounded_batches() {
    let memory = Memory::default();
    let mut template = template();
    template.configuration.starter_tasks =
        vec![template.configuration.starter_tasks[0].clone(); 21];
    let input = request(&template);
    let service = Service::new(&memory, &memory, &memory);
    let attribution = Attribution::direct(activity::Actor::new_from_user(
        MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
    ));
    let result = service
        .apply("owner", &template, input, &attribution)
        .await
        .unwrap();
    assert_eq!(result.state, ApplyState::Complete);
    assert_eq!(result.completed_tasks, 21);
    assert_eq!(
        memory
            .tasks
            .lock()
            .unwrap()
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        vec![10, 10, 1]
    );
}

#[test]
fn untagged_project_dates_keep_their_exact_instants_and_precision() {
    let start = chrono::DateTime::parse_from_rfc3339("2026-03-10T15:30:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let due = chrono::DateTime::parse_from_rfc3339("2026-03-14T18:45:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let mut input = CreateInitiativeRequest {
        property_values: vec![
            initiative::domain::models::InitialPropertyValue {
                property_definition_id: SystemPropertyKey::START_DATE_UUID,
                value: SetPropertyValue::Date {
                    value: start,
                    has_time: true,
                },
            },
            initiative::domain::models::InitialPropertyValue {
                property_definition_id: SystemPropertyKey::DUE_DATE_UUID,
                value: SetPropertyValue::Date {
                    value: due,
                    has_time: true,
                },
            },
        ],
        ..Default::default()
    };
    let original = input.clone();
    let days = project_dates(
        &mut input,
        None,
        NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
        chrono_tz::America::Los_Angeles,
        &HashSet::new(),
        &HashSet::new(),
    )
    .unwrap();
    assert_eq!(
        days,
        (
            Some(NaiveDate::from_ymd_opt(2026, 3, 10).unwrap()),
            Some(NaiveDate::from_ymd_opt(2026, 3, 14).unwrap())
        )
    );
    assert_eq!(input, original);
}
