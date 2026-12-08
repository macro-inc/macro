use chrono::{DateTime, Utc};
use macro_uuid::{Uuid, generate_uuid_v7};
use model_owner::{Owner, OwnerType};
use serde_json::json;

use routine_program::{AgentStep, RoutineProgram};

use super::{
    ActionConfiguration, ActionConfigurationUpdate, ActionKind, MAX_ACTION_TIME,
    ResolvedTaskTarget, RoutineAppsError, RunVisibility, Schedule, ScheduledAction,
    TaskTargetError,
};
use crate::event_runs::ConfigurationRevision;
use crate::event_trigger::ActionTrigger;

#[test]
fn create_and_update_bodies_normalize_to_the_same_configuration() {
    let input = json!({"name":"routine", "kind":"Agent", "task":{}, "enabled":true,
        "trigger":{"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"}});
    let stored = ScheduledAction {
        automated_runs: None,
        armed_by: None,
        enabled: false,
        ..action_owned_by(Owner::from_principal_str(USER_PRINCIPAL).unwrap())
    };
    let create: ActionConfiguration = serde_json::from_value(input.clone()).unwrap();
    let update: ActionConfigurationUpdate = serde_json::from_value(input).unwrap();
    let create = serde_json::to_value(create).unwrap();
    let update = serde_json::to_value(update.into_configuration(&stored)).unwrap();
    assert_eq!(create, update);
    assert_eq!(create["trigger"]["type"], "cron");
}

/// The cron-only body that predates `trigger` is no longer accepted.
#[test]
fn top_level_schedules_are_rejected() {
    let input = json!({"name":"routine", "kind":"Agent", "task":{}, "enabled":true,
        "schedule":"0 0 9 * * *", "timezone":"UTC"});
    for error in [
        serde_json::from_value::<ActionConfiguration>(input.clone())
            .unwrap_err()
            .to_string(),
        serde_json::from_value::<ActionConfigurationUpdate>(input)
            .unwrap_err()
            .to_string(),
    ] {
        assert!(error.starts_with("unknown field `schedule`"), "{error}");
    }
}

#[test]
fn updates_may_omit_activation_but_creates_may_not() {
    let input = json!({"name":"routine", "kind":"Agent", "task":{},
        "trigger":{"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"}});
    for enabled in [false, true] {
        let stored = ScheduledAction {
            automated_runs: None,
            armed_by: None,
            enabled,
            ..action_owned_by(Owner::from_principal_str(USER_PRINCIPAL).unwrap())
        };
        let update: ActionConfigurationUpdate = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(update.into_configuration(&stored).enabled, enabled);
    }
    assert!(serde_json::from_value::<ActionConfiguration>(input).is_err());
}

/// Runs start unlisted unless a create says otherwise, and an update that
/// omits the setting, as every client from before it does, keeps it.
#[test]
fn run_visibility_defaults_to_unlisted_and_omitting_it_keeps_the_stored_value() {
    let canonical = json!({"name":"routine", "kind":"Agent", "task":{}, "enabled":true,
        "trigger":{"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"}});
    let with = |visibility: &str| {
        let mut input = canonical.clone();
        input["run_visibility"] = json!(visibility);
        input
    };
    let create = |input: serde_json::Value| {
        serde_json::from_value::<ActionConfiguration>(input)
            .unwrap()
            .run_visibility
    };
    assert_eq!(create(canonical.clone()), RunVisibility::Unlisted);
    assert_eq!(create(with("listed")), RunVisibility::Listed);

    let stored = ScheduledAction {
        automated_runs: None,
        armed_by: None,
        run_visibility: RunVisibility::Listed,
        ..action_owned_by(Owner::from_principal_str(USER_PRINCIPAL).unwrap())
    };
    let update = |input: serde_json::Value| {
        serde_json::from_value::<ActionConfigurationUpdate>(input)
            .unwrap()
            .into_configuration(&stored)
            .run_visibility
    };
    assert_eq!(update(canonical.clone()), RunVisibility::Listed);
    assert_eq!(update(with("unlisted")), RunVisibility::Unlisted);
    assert!(serde_json::from_value::<ActionConfiguration>(with("hidden")).is_err());
}

#[test]
fn an_update_keeps_sets_or_resets_the_automated_run_limit() {
    use crate::cascade::{AutomatedRuns, RunsPerHour};
    let canonical = json!({"name":"routine", "kind":"Agent", "task":{}, "enabled":true,
        "trigger":{"type":"cron", "schedule":"0 0 9 * * *", "timezone":"UTC"}});
    let stored = ScheduledAction {
        automated_runs: Some(AutomatedRuns::Never),
        armed_by: None,
        ..action_owned_by(Owner::from_principal_str(USER_PRINCIPAL).unwrap())
    };
    let update = |runs: Option<serde_json::Value>| {
        let mut input = canonical.clone();
        if let Some(runs) = runs {
            input["automated_runs"] = runs;
        }
        serde_json::from_value::<ActionConfigurationUpdate>(input)
            .unwrap()
            .into_configuration(&stored)
            .automated_runs
    };
    assert_eq!(update(None), Some(AutomatedRuns::Never));
    assert_eq!(
        update(Some(json!({"kind": "per_hour", "runs": 5}))),
        Some(AutomatedRuns::PerHour {
            runs: RunsPerHour::new(5).unwrap()
        })
    );
    // `null` goes back to the default limit.
    assert_eq!(update(Some(serde_json::Value::Null)), None);
}

/// A five-field cron is what most callers write first; the rejection must say
/// which format is expected.
#[test]
fn rejected_schedules_explain_the_cron_format_for_create_and_update() {
    let input = json!({"name":"routine", "kind":"Agent", "task":{}, "enabled":true,
        "trigger":{"type":"cron", "schedule":"*/10 * * * *", "timezone":"UTC"}});
    for error in [
        serde_json::from_value::<ActionConfiguration>(input.clone())
            .unwrap_err()
            .to_string(),
        serde_json::from_value::<ActionConfigurationUpdate>(input)
            .unwrap_err()
            .to_string(),
    ] {
        assert_eq!(
            error,
            "cron schedule `*/10 * * * *` has 5 fields; use 6 or 7 \
             (second minute hour day-of-month month day-of-week [year]), \
             e.g. `0 */10 * * * *` for every ten minutes"
        );
    }
}

#[test]
fn rejected_requests_name_the_missing_field() {
    let input = json!({"name":"routine", "kind":"Agent", "task":{},
        "trigger":{"type":"cron", "schedule":"0 */10 * * * *", "timezone":"UTC"}});
    assert_eq!(
        serde_json::from_value::<ActionConfiguration>(input)
            .unwrap_err()
            .to_string(),
        "missing field `enabled`"
    );
}

/// The single agent step a stored task resolves to.
fn agent_step(payload: serde_json::Value) -> AgentStep {
    RoutineProgram::from_task(&payload).unwrap().agent_steps()[0].clone()
}

#[test]
fn legacy_tasks_keep_their_model_target_and_instructions() {
    let step = agent_step(json!({
        "model": "claude-sonnet-4-5",
        "prompt": "",
        "user_prompt": "stored user instructions",
    }));
    let ResolvedTaskTarget::Model { model } = ResolvedTaskTarget::of(&step).unwrap() else {
        panic!("expected a model target");
    };
    assert_eq!(model, "claude-sonnet-4-5");
    assert_eq!(step.instructions, "stored user instructions");
    assert_eq!(serde_json::to_value(ActionKind::Agent).unwrap(), "Agent");
}

#[test]
fn agent_steps_resolve_persona_default_or_explicit_model_override() {
    let bot_id = generate_uuid_v7();
    for model in [None, Some("runtime-specific/unlisted-model")] {
        let mut payload = json!({
            "steps": [{ "type": "agent", "agent": { "bot_id": bot_id }, "instructions": "go" }],
        });
        if let Some(model) = model {
            payload["steps"][0]["model"] = json!(model);
        }
        let step = agent_step(payload);
        let ResolvedTaskTarget::Agent {
            bot_id: resolved_bot,
            model: resolved_model,
        } = ResolvedTaskTarget::of(&step).unwrap()
        else {
            panic!("expected an agent target");
        };
        assert_eq!(resolved_bot.as_uuid(), bot_id);
        assert_eq!(resolved_model, model);
    }
}

#[test]
fn null_model_uses_agent_default_and_null_agent_uses_model() {
    let step = agent_step(json!({
        "agent": { "bot_id": generate_uuid_v7() }, "model": null,
        "prompt": "system", "user_prompt": "user",
    }));
    assert!(matches!(
        ResolvedTaskTarget::of(&step).unwrap(),
        ResolvedTaskTarget::Agent { model: None, .. }
    ));

    let step = agent_step(json!({
        "agent": null, "model": "custom-model",
        "prompt": "system", "user_prompt": "user",
    }));
    assert!(matches!(
        ResolvedTaskTarget::of(&step).unwrap(),
        ResolvedTaskTarget::Model { model } if model == "custom-model"
    ));
}

#[test]
fn malformed_bot_ids_are_rejected_even_with_a_model() {
    for agent in [
        json!({ "bot_id": "not-a-uuid" }),
        json!({ "bot_id": "" }),
        json!({ "bot_id": format!("bot|{}", generate_uuid_v7()) }),
        json!({ "bot_id": null }),
        json!({}),
    ] {
        assert!(
            RoutineProgram::from_task(&json!({
                "agent": agent, "model": "valid-model",
                "prompt": "system", "user_prompt": "user",
            }))
            .is_err()
        );
    }
}

#[test]
fn supplied_model_must_be_nonblank_for_both_target_forms() {
    for model in ["", " ", "\t\n", "\u{2003}"] {
        for agent in [json!(null), json!({ "bot_id": generate_uuid_v7() })] {
            // A single-agent task with a blank model doesn't parse.
            let task = json!({
                "agent": agent, "model": model,
                "prompt": "system", "user_prompt": "user",
            });
            assert!(RoutineProgram::from_task(&task).is_err());
            // An agent step with one parses, then has no target.
            let step = AgentStep {
                model: Some(model.to_owned()),
                agent: serde_json::from_value(agent).unwrap(),
                instructions: "user".to_owned(),
            };
            assert_eq!(
                ResolvedTaskTarget::of(&step),
                Err(TaskTargetError::BlankModel)
            );
        }
    }
    let step = agent_step(json!({ "model": " custom/model ", "prompt": "", "user_prompt": "u" }));
    assert_eq!(
        ResolvedTaskTarget::of(&step),
        Ok(ResolvedTaskTarget::Model {
            model: " custom/model "
        }),
        "do not rewrite model IDs"
    );
}

#[test]
fn missing_target_never_uses_stored_instructions_as_a_model() {
    for fields in [json!({}), json!({ "agent": null, "model": null })] {
        let mut payload = fields;
        payload["prompt"] = json!("claude-sonnet-4-5");
        payload["user_prompt"] = json!("instructions");
        assert_eq!(
            ResolvedTaskTarget::of(&agent_step(payload)),
            Err(TaskTargetError::MissingTarget)
        );
    }
}

const DAILY_9AM: &str = "0 0 9 * * *";
const USER_PRINCIPAL: &str = "macro|sched-owner@macro.com";

fn action_owned_by(owner: Owner) -> ScheduledAction {
    let now = Utc::now();
    let schedule = Schedule::from_cron(DAILY_9AM.to_string()).expect("valid cron");
    let timezone = chrono_tz::UTC;
    let next_run_at = schedule
        .next_run_after_now(timezone)
        .expect("schedule has a future firing");
    ScheduledAction {
        automated_runs: None,
        armed_by: None,
        id: Some(generate_uuid_v7()),
        owner,
        name: "standup".to_string(),
        trigger: ActionTrigger::Cron { schedule, timezone },
        kind: ActionKind::Agent,
        created_at: now,
        updated_at: now,
        configuration_revision: ConfigurationRevision::INITIAL,
        event_activated_at: None,
        task: json!({}),
        claimed: None,
        next_run_at: Some(next_run_at),
        enabled: true,
        run_visibility: RunVisibility::Unlisted,
        template_id: None,
        appearance: entity_kind::EntityAppearance::default(),
        suggestion_id: None,
        description: String::new(),
        sub_routine: None,
    }
}

fn bot_principal(bot_id: Uuid) -> String {
    format!("bot|{}", bot_id.hyphenated())
}

/// The `owner` column still has a foreign key to `"User"`, so only user-owned
/// rows can be stored today. Decoding is the part that has to be ready first:
/// a bot principal must round-trip into the model rather than fail to parse.
#[test]
fn bot_owner_principal_decodes_as_a_bot() {
    let bot_id = generate_uuid_v7();
    let owner = Owner::from_principal_str(&bot_principal(bot_id))
        .expect("a bot principal should decode into a typed owner");

    assert_eq!(owner.owner_type(), OwnerType::Bot);
    assert_eq!(owner.principal_id(), bot_principal(bot_id));
}

#[test]
fn owner_user_returns_the_user_for_a_user_owned_action() {
    let action = action_owned_by(
        Owner::from_principal_str(USER_PRINCIPAL).expect("a user principal should decode"),
    );

    let owner = action.owner_user().expect("a user-owned action has a user");
    assert_eq!(owner.to_string(), USER_PRINCIPAL);
}

#[test]
fn owner_user_rejects_a_bot_owned_action() {
    let action = action_owned_by(
        Owner::from_principal_str(&bot_principal(generate_uuid_v7()))
            .expect("a bot principal should decode"),
    );

    let error = action
        .owner_user()
        .expect_err("execution should refuse a bot-owned action");
    assert_eq!(error.owner_type, OwnerType::Bot);
}

#[test]
fn owner_user_rejects_a_team_owned_action() {
    let team_id = generate_uuid_v7();
    let action = action_owned_by(
        Owner::from_principal_str(&team_id.hyphenated().to_string())
            .expect("a team principal should decode"),
    );

    let error = action
        .owner_user()
        .expect_err("execution should refuse a team-owned action");
    assert_eq!(error.owner_type, OwnerType::Team);
}

#[test]
fn owner_serializes_as_the_bare_principal_string() {
    let action = action_owned_by(
        Owner::from_principal_str(USER_PRINCIPAL).expect("a user principal should decode"),
    );

    let encoded = serde_json::to_value(&action).expect("action should serialize");
    assert_eq!(encoded["owner"], json!(USER_PRINCIPAL));

    let decoded: ScheduledAction =
        serde_json::from_value(encoded).expect("action should round-trip");
    assert_eq!(decoded.owner, action.owner);
    assert!(matches!(decoded.trigger, ActionTrigger::Cron { .. }));
    assert!(decoded.next_run_at.is_some());
    assert_eq!(decoded.event_activated_at, None);
}

#[test]
fn event_action_round_trips_without_cron_fields() {
    let mut action = action_owned_by(Owner::from_principal_str(USER_PRINCIPAL).unwrap());
    action.trigger = serde_json::from_value(json!({
        "type": "events",
        "filters": [{ "events": ["document.created"] }]
    }))
    .unwrap();
    action.next_run_at = None;
    action.event_activated_at = Some(Utc::now());
    let encoded = serde_json::to_value(&action).unwrap();
    assert_eq!(encoded["trigger"]["type"], "events");
    assert_eq!(encoded["next_run_at"], json!(null));
    assert!(encoded.get("schedule").is_none());
    assert!(encoded.get("timezone").is_none());
    let decoded: ScheduledAction = serde_json::from_value(encoded).unwrap();
    assert!(matches!(decoded.trigger, ActionTrigger::Events { .. }));
    assert_eq!(decoded.next_run_at, None);
    assert_eq!(decoded.event_activated_at, action.event_activated_at);
    assert_eq!(
        decoded.configuration_revision,
        ConfigurationRevision::INITIAL
    );
}

#[test]
fn claim_expires_at_is_claimed_plus_the_maximum_run_time() {
    let mut action =
        action_owned_by(Owner::from_principal_str(USER_PRINCIPAL).expect("user principal"));
    assert_eq!(action.claim_expires_at(), None);

    let claimed = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
        .expect("timestamp")
        .with_timezone(&Utc);
    action.claimed = Some(claimed);
    assert_eq!(action.claim_expires_at(), Some(claimed + MAX_ACTION_TIME));
}

#[test]
fn a_refusal_over_apps_names_them_for_the_run_history() {
    let apps = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    for (error, expected) in [
        (
            RoutineAppsError::NotConnected(vec![]),
            "Under Connections on the routine's page, connect every app it requires, then run it again.",
        ),
        (
            RoutineAppsError::NotConnected(apps(&["GitHub"])),
            "This routine needs GitHub connected. Connect it under Connections on the routine's page, then run it again.",
        ),
        (
            RoutineAppsError::NotConnected(apps(&["GitHub", "Slack"])),
            "This routine needs GitHub and Slack connected. Under Connections on the routine's page, connect any that aren't, then run it again.",
        ),
        (
            RoutineAppsError::NotConnected(apps(&["GitHub", "Notion", "Slack"])),
            "This routine needs GitHub, Notion and Slack connected. Under Connections on the routine's page, connect any that aren't, then run it again.",
        ),
        (
            RoutineAppsError::Unsupported(vec![]),
            "The agent this routine runs on can't use apps. Remove its apps from the routine or pick another agent, then run it again.",
        ),
        (
            RoutineAppsError::Unsupported(apps(&["GitHub", "Notion", "Slack"])),
            "The agent this routine runs on can't use apps. Remove GitHub, Notion and Slack from the routine or pick another agent, then run it again.",
        ),
    ] {
        assert_eq!(error.to_string(), expected);
    }
}
