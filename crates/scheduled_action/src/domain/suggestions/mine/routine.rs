//! The routine that does what a [`MinedRule`] says, with every judgment the
//! rule made (its senders, label, destination, assignee, project) as a value
//! its owner changes on the card.

use routine_program::{CodeStep, RoutineProgram, Step};
use serde_json::{Value, json};

use super::{Act, MinedRule, Replay};
use crate::domain::models::{ActionConfiguration, ActionKind};

#[cfg(test)]
mod test;

const SENDERS: &str = include_str!("senders.ts");
const LABEL: &str = include_str!("label.ts");
const ARCHIVE: &str = include_str!("archive.ts");
const REPLY: &str = include_str!("reply.ts");
const FORWARD: &str = include_str!("forward.ts");
const TASK: &str = include_str!("task.ts");
/// Where `task.ts` puts the project, when the rule has one.
const PROJECT_SLOT: &str = "    ...PROJECT,\n";

/// The longest card title, as the feed takes it.
const MAX_TITLE_CHARS: usize = suggestions::domain::check::MAX_TITLE_CHARS;
/// The longest reason, as suggestions take it.
const MAX_REASON_CHARS: usize = super::super::decode::MAX_REASON_CHARS;

/// Makes a title or reason naming the senders it is given.
type Titled<'a> = Box<dyn Fn(&str) -> String + 'a>;

/// The knob holding where a forward goes.
const FORWARD_TO: &str = "forwardTo";
const LABEL_KNOB: &str = "label";

/// How a reply draft reads unless its owner says otherwise.
const REPLY_STYLE: &str = "Keep it as short as a reply I would write myself, friendly and direct.";

/// A rule as the suggestion that offers it.
#[derive(Debug, Clone, PartialEq)]
pub struct MinedSuggestion {
    /// Switched off, for its owner to review.
    pub routine: ActionConfiguration,
    /// The card's title, naming the senders.
    pub title: String,
    /// What the person did, in numbers, in a line.
    pub reason: String,
    /// The rule replayed over the month: the count and examples the card
    /// shows.
    pub evidence: Replay,
    /// 0 to 100, from how often it would have acted.
    pub importance: u8,
    /// Its replay's agreement.
    pub keep_probability: f32,
}

/// The routine for `rule`, owned by `owner` (a Macro user id), who is the
/// assignee of the tasks it makes. Fails only if a knob it writes doesn't
/// read back, which its tests rule out.
pub fn routine(rule: &MinedRule, owner: &str) -> Result<MinedSuggestion, serde_json::Error> {
    let senders = rule
        .senders
        .iter()
        .map(|(key, _)| key.as_knob())
        .collect::<Vec<_>>()
        .join(", ");
    let senders_knob = json!({
        "type": "text",
        "name": "senders",
        "label": "Senders: addresses or domains, separated by commas",
        "value": senders,
    });
    let Replay {
        fires,
        agreed,
        days,
        ..
    } = rule.replay;
    let (name, description, step_title, summary, source, knobs, sentence, did) = match &rule.act {
        Act::Label(label) => (
            Box::new(|who: &str| format!("Label {who} mail")) as Titled<'_>,
            "Labels new email from these senders, as you did.".to_owned(),
            "Label their mail",
            "Gives new email from these senders your label, and archives it when you skip the inbox. It never archives a thread you have written in.",
            LABEL.to_owned(),
            json!([
                senders_knob,
                { "type": "text", "name": LABEL_KNOB, "label": "Label", "value": label },
                { "type": "boolean", "name": "skipInbox", "label": "Skip the inbox", "value": rule.skip_inbox },
            ]),
            "Label new email from {senders} as {label}, and skip the inbox: {skipInbox}.",
            format!("labeled {agreed} of {fires} emails from {{who}} as {label}"),
        ),
        Act::Archive => (
            Box::new(|who: &str| format!("Archive {who} mail")) as Titled<'_>,
            "Archives new email from these senders, as you did.".to_owned(),
            "Archive their mail",
            "Archives new email from these senders. It never archives a thread you have written in.",
            ARCHIVE.to_owned(),
            json!([senders_knob]),
            "Archive new email from {senders}.",
            format!("archived {agreed} of {fires} emails from {{who}} without answering"),
        ),
        Act::Reply => (
            Box::new(|who: &str| format!("Draft replies to {who}")) as Titled<'_>,
            "Drafts a reply to new email from these senders, as you answer them.".to_owned(),
            "Draft a reply",
            "Drafts your reply to new email from these senders with AI, for you to edit and send. It skips threads that hold a draft.",
            REPLY.to_owned(),
            json!([
                senders_knob,
                { "type": "text", "name": "style", "label": "How replies should read", "value": REPLY_STYLE },
            ]),
            "Draft a reply to new email from {senders}. {style}",
            format!("replied to {agreed} of {fires} emails from {{who}}"),
        ),
        Act::Forward(to) => (
            Box::new(|who: &str| format!("Draft forwards of {who} mail")) as Titled<'_>,
            "Drafts a forward of new email from these senders, as you forwarded it.".to_owned(),
            "Draft a forward",
            "Drafts a forward of new email from these senders, for you to send. Attachments stay on the original.",
            FORWARD.to_owned(),
            json!([
                senders_knob,
                { "type": "text", "name": FORWARD_TO, "label": "Forward to", "value": to },
            ]),
            "Draft a forward of new email from {senders} to {forwardTo}.",
            format!("forwarded {agreed} of {fires} emails from {{who}}"),
        ),
        Act::Task => {
            let mut knobs = vec![
                senders_knob,
                json!({
                    "type": "entity",
                    "name": "assignee",
                    "label": "Assignee",
                    "entity_types": ["user"],
                    "value": { "type": "user", "id": owner },
                }),
            ];
            let source = match &rule.project {
                Some(project) => {
                    knobs.push(json!({
                        "type": "entity",
                        "name": "project",
                        "label": "Project",
                        "entity_types": ["initiative"],
                        "value": { "type": "initiative", "id": project },
                    }));
                    TASK.replace(PROJECT_SLOT, "    initiative: knobs.project,\n")
                }
                None => TASK.replace(PROJECT_SLOT, ""),
            };
            (
                Box::new(|who: &str| format!("Make tasks from {who} mail")) as Titled<'_>,
                "Makes a task of new email from these senders, as you did.".to_owned(),
                "Make a task",
                "Makes a task of each new email from these senders, linking the email, unless one already exists for its conversation.",
                source,
                Value::Array(knobs),
                "Make a task for each new email from {senders}.",
                format!("made a task of {agreed} of {fires} emails from {{who}}"),
            )
        }
    };
    let names: Vec<&str> = rule.senders.iter().map(|(_, name)| name.as_str()).collect();
    let name = fit(name, &names, MAX_TITLE_CHARS);
    let reason = fit(
        |who: &str| format!("You {} in the last {days} days.", did.replace("{who}", who)),
        &names,
        MAX_REASON_CHARS,
    );
    let step = CodeStep {
        id: None,
        title: step_title.to_owned(),
        summary: summary.to_owned(),
        source: format!("{source}{SENDERS}"),
        knobs: serde_json::from_value(knobs)?,
        sentence: Some(sentence.to_owned()),
    };
    let program = RoutineProgram::new(vec![Step::Code(step)]);
    let routine = ActionConfiguration {
        name: name.clone(),
        trigger: serde_json::from_value(json!({
            "type": "events",
            "filters": [{ "events": ["email.message_received"] }],
        }))?,
        kind: ActionKind::Agent,
        task: serde_json::to_value(&program)?,
        enabled: false,
        run_visibility: Default::default(),
        description,
        appearance: None,
    };
    let per_week = f64::from(fires) * 7.0 / f64::from(days.max(1));
    Ok(MinedSuggestion {
        routine,
        title: name,
        reason,
        importance: (40.0 + per_week * 10.0).clamp(40.0, 90.0) as u8,
        keep_probability: rule.replay.agreement() as f32,
        evidence: rule.replay.clone(),
    })
}

/// What makes two mined routines the same suggestion from one month to the
/// next: what they do (their description), the label they give and where a
/// forward goes, not whom from, which drifts. The title and description name
/// no knob value, so an edited knob never leaves them stale.
pub fn identity(routine: &ActionConfiguration) -> String {
    let values = serde_json::from_value::<RoutineProgram>(routine.task.clone())
        .ok()
        .and_then(|program| {
            program.steps.iter().find_map(|step| match step {
                Step::Code(step) => Some(step.knob_values()),
                Step::Agent(_) => None,
            })
        })
        .unwrap_or_default();
    let value = |name: &str| {
        values
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_lowercase()
    };
    format!(
        "{}\n{}\n{}",
        routine.description.trim().to_lowercase(),
        value(LABEL_KNOB),
        value(FORWARD_TO)
    )
}

/// `make` of the most senders named that fits in `max` characters: "A",
/// "A and B", "A, B and 3 others", down to "A and 9 others".
fn fit(make: impl Fn(&str) -> String, names: &[&str], max: usize) -> String {
    let fits = |text: &String| text.chars().count() <= max;
    for shown in (1..=names.len().min(3)).rev() {
        let text = make(&who(names, shown));
        if fits(&text) {
            return text;
        }
    }
    let text = make("these senders");
    text.chars().take(max).collect()
}

/// The first `shown` of `names`, and how many others: "A", "A and B",
/// "A, B and 3 others".
fn who(names: &[&str], shown: usize) -> String {
    let mut parts: Vec<String> = names
        .iter()
        .take(shown)
        .map(|name| (*name).to_owned())
        .collect();
    match names.len().saturating_sub(parts.len()) {
        0 => {}
        1 => parts.push("1 other".to_owned()),
        rest => parts.push(format!("{rest} others")),
    }
    match parts.split_last() {
        None => "these senders".to_owned(),
        Some((last, [])) => last.clone(),
        Some((last, first)) => format!("{} and {last}", first.join(", ")),
    }
}
