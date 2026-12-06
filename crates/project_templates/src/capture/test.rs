use super::*;
use chrono::DateTime;
use models_properties::shared::DateValue;

const LOS_ANGELES: Tz = chrono_tz::America::Los_Angeles;
const DUE: Uuid = SystemPropertyKey::DUE_DATE_UUID;

fn due(value: DateValue) -> Vec<CapturedProperty> {
    vec![CapturedProperty {
        id: DUE,
        multi: false,
        metadata: false,
        data_type: models_properties::DataType::Date,
        owner: models_properties::PropertyOwner::System,
        value: Some(PropertyValue::Date(value)),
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

const ANA: &str = "macro|ana@example.com";
const PROJECT_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a001";
const TASK_AGENT: &str = "bot|01928f3e-6a2b-7c3d-8e4f-00000000a002";

fn people(id: Uuid, multi: bool, ids: &[&str]) -> CapturedProperty {
    CapturedProperty {
        id,
        multi,
        metadata: false,
        data_type: models_properties::DataType::Entity,
        owner: models_properties::PropertyOwner::System,
        value: Some(PropertyValue::EntityRef(
            ids.iter()
                .map(|id| models_properties::EntityReference {
                    entity_id: (*id).into(),
                    entity_type: models_properties::EntityType::User,
                    specific_message_id: None,
                })
                .collect(),
        )),
    }
}

fn bot(id: &str) -> BotIdStr<'static> {
    BotIdStr::try_from(id.to_owned()).unwrap()
}

#[test]
fn a_starter_keeps_its_own_agent_and_never_an_agent_as_its_assignee() {
    let task = vec![
        people(
            SystemPropertyKey::ASSIGNEES_UUID,
            true,
            &[PROJECT_AGENT, ANA],
        ),
        people(SystemPropertyKey::AGENT_UUID, false, &[TASK_AGENT]),
    ];
    let (assignee, agent) = starter_people(&task, Some(&bot(PROJECT_AGENT)));
    assert!(matches!(assignee, StarterAssignee::Person { user_id } if user_id == ANA));
    assert_eq!(agent, Some(bot(TASK_AGENT)));
}

#[test]
fn a_starter_under_the_projects_agent_takes_it_from_the_project() {
    let task = vec![
        people(SystemPropertyKey::ASSIGNEES_UUID, true, &[PROJECT_AGENT]),
        people(SystemPropertyKey::AGENT_UUID, false, &[PROJECT_AGENT]),
    ];
    let (assignee, agent) = starter_people(&task, Some(&bot(PROJECT_AGENT)));
    assert!(matches!(assignee, StarterAssignee::Unassigned));
    assert_eq!(agent, None);
}

#[test]
fn the_projects_agent_is_a_default_and_a_starters_its_own_setting() {
    let agent_property = vec![people(
        SystemPropertyKey::AGENT_UUID,
        false,
        &[PROJECT_AGENT],
    )];
    assert_eq!(agent(&agent_property), Some(bot(PROJECT_AGENT)));
    let (ids, defaults) = values(&agent_property, true);
    assert_eq!(ids, vec![SystemPropertyKey::AGENT_UUID]);
    assert!(matches!(
        &defaults[..],
        [PropertyDefault { property_id, value: SetPropertyValue::EntityReference { reference } }]
            if *property_id == SystemPropertyKey::AGENT_UUID && reference.entity_id == PROJECT_AGENT
    ));
    let (ids, defaults) = values(&agent_property, false);
    assert_eq!(ids, vec![SystemPropertyKey::AGENT_UUID]);
    assert!(defaults.is_empty());
}
