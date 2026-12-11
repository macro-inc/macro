use super::*;
use chrono::DateTime;
use properties_types::shared::DateValue;
use system_properties_core::model::StatusOption;

const LOS_ANGELES: Tz = chrono_tz::America::Los_Angeles;
const DUE: Uuid = SystemPropertyKey::DUE_DATE_UUID;

fn due(value: DateValue) -> Vec<CapturedProperty> {
    vec![CapturedProperty {
        id: DUE,
        multi: false,
        metadata: false,
        data_type: properties_types::DataType::Date,
        owner: properties_types::PropertyOwner::System,
        value: Some(PropertyValue::Date(value)),
        status_completed: false,
    }]
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn on(text: &str) -> Option<NaiveDate> {
    Some(text.parse().unwrap())
}

#[test]
fn a_captured_whole_day_names_the_day_it_is_read_as() {
    let stored_day = due(DateValue::new(at("2026-12-11T00:00:00Z")));
    assert_eq!(day(&stored_day, DUE, LOS_ANGELES), on("2026-12-11"));
    let local_midnight = due(DateValue::new(at("2026-12-11T08:00:00Z")));
    assert_eq!(day(&local_midnight, DUE, LOS_ANGELES), on("2026-12-11"));
    let timed = due(DateValue::with_time(at("2026-12-11T00:00:00Z")));
    assert_eq!(day(&timed, DUE, LOS_ANGELES), on("2026-12-10"));
}

/// A project of three tasks, the middle one completed, that records which
/// task bodies capture asks for and can leave one body out.
struct ThreeTasks {
    body_requests: std::sync::Mutex<Vec<Vec<String>>>,
    missing_body: Option<&'static str>,
}

impl Source for ThreeTasks {
    async fn project(
        &self,
        _receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<CapturedProject, Error> {
        Ok(CapturedProject {
            title: "Launch".to_owned(),
            markdown: String::new(),
            properties: Vec::new(),
            task_ids: vec!["first".to_owned(), "done".to_owned(), "last".to_owned()],
        })
    }

    async fn task_properties(
        &self,
        _receipt: &EntityAccessReceipt<ViewAccessLevel>,
        ids: &[String],
    ) -> Result<HashMap<String, Vec<CapturedProperty>>, Error> {
        Ok(ids
            .iter()
            .map(|id| {
                let status = if id == "done" {
                    StatusOption::COMPLETED_UUID
                } else {
                    StatusOption::NOT_STARTED_UUID
                };
                let property = CapturedProperty {
                    id: SystemPropertyKey::STATUS_UUID,
                    multi: false,
                    metadata: false,
                    data_type: properties_types::DataType::SelectString,
                    owner: properties_types::PropertyOwner::System,
                    value: Some(PropertyValue::SelectOption(vec![status])),
                    status_completed: id == "done",
                };
                (id.clone(), vec![property])
            })
            .collect())
    }

    async fn tasks(
        &self,
        _receipt: &EntityAccessReceipt<ViewAccessLevel>,
        ids: &[String],
    ) -> Result<HashMap<String, CapturedTask>, Error> {
        self.body_requests.lock().unwrap().push(ids.to_vec());
        Ok(ids
            .iter()
            .filter(|id| Some(id.as_str()) != self.missing_body)
            .map(|id| {
                let task = CapturedTask {
                    title: format!("Task {id}"),
                    markdown: String::new(),
                };
                (id.clone(), task)
            })
            .collect())
    }
}

fn viewer() -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::try_new_authenticated_user(
        macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap(),
        entity_access_core::models::Entity {
            entity_id: Uuid::nil().to_string(),
            entity_type: entity_access_core::models::EntityType::Initiative,
        },
        entity_access_core::models::EntityPermission::AccessLevel {
            access_level: entity_access_core::models::AccessLevel::View,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn capture_reads_open_task_bodies_in_one_batch_and_keeps_project_order() {
    let service = Service(ThreeTasks {
        body_requests: std::sync::Mutex::new(Vec::new()),
        missing_body: None,
    });

    let configuration = service.capture(viewer(), "UTC").await.unwrap();

    let titles: Vec<_> = configuration
        .starter_tasks
        .iter()
        .map(|task| task.configuration.title.clone().unwrap())
        .collect();
    assert_eq!(titles, ["Task first", "Task last"]);
    assert_eq!(
        *service.0.body_requests.lock().unwrap(),
        [vec!["first".to_owned(), "last".to_owned()]]
    );
}

#[tokio::test]
async fn capture_refuses_a_project_when_an_open_task_body_is_missing() {
    let service = Service(ThreeTasks {
        body_requests: std::sync::Mutex::new(Vec::new()),
        missing_body: Some("last"),
    });

    let result = service.capture(viewer(), "UTC").await;

    assert!(matches!(result, Err(Error::Invalid)));
}
