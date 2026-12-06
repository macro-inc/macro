//! Draws Email routines from bench people's months of mail, for the
//! suggestions bench (`crates/ai/suggestions/suggestion_generation/bench/mine.ts`).
//!
//! Reads one JSON document on stdin: the limits to sweep and each person's
//! mail, with the time to split their month at. For each person and limits it
//! writes the routines drawn from the whole month (as their cards would show
//! them, with the time drawing took), and the routines drawn from the mail
//! before the split replayed over the mail after it.

use std::io::Read;
use std::time::Instant;

use chrono::{DateTime, Utc};
use rootcause::Report;
use routine_program::{RoutineProgram, Step};
use scheduled_action_core::suggestions::mine::{
    self, MailboxMessage, MineLimits, Month, Sender, routine,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Times each person's month is drawn from, to time the median.
const TIMING_RUNS: usize = 15;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    limits: Vec<Limits>,
    people: Vec<Person>,
}

#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
struct Limits {
    agreement: f64,
    min_fires: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Person {
    id: String,
    /// Who the routines' tasks are assigned to.
    owner: String,
    messages: Vec<Message>,
    /// When the month is read.
    now: DateTime<Utc>,
    /// Rules are drawn from the mail before this and scored on the mail
    /// after it.
    split: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    inbox: String,
    thread: Option<String>,
    from: Option<From>,
    to: Vec<String>,
    subject: Option<String>,
    labels: Vec<String>,
    at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct From {
    name: Option<String>,
    address: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Output {
    person: String,
    limits: Limits,
    /// Received messages observed over the whole month.
    observed: usize,
    days: u16,
    /// Median time to observe the month, draw its rules and write their
    /// routines.
    micros: u128,
    rules: Vec<Rule>,
    heldout: Vec<Heldout>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Rule {
    kind: &'static str,
    title: String,
    reason: String,
    senders: Vec<String>,
    names: Vec<String>,
    knobs: Map<String, Value>,
    fires: u32,
    agreed: u32,
    examples: Vec<mine::ReplayExample>,
    /// The mail it fired on, to score against the person's streams.
    fired: Vec<Fired>,
}

#[derive(Serialize)]
struct Fired {
    from: String,
    subject: String,
    at: DateTime<Utc>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Heldout {
    kind: &'static str,
    title: String,
    senders: Vec<String>,
    train_fires: u32,
    train_agreed: u32,
    test_fires: u32,
    test_agreed: u32,
}

fn main() -> Result<(), Report> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| rootcause::report!(error))?;
    let input: Input = serde_json::from_str(&text).map_err(|error| rootcause::report!(error))?;
    let mut out = Vec::new();
    for person in &input.people {
        let messages: Vec<MailboxMessage> = person.messages.iter().map(mailbox).collect();
        for limits in &input.limits {
            out.push(run(person, &messages, *limits)?);
        }
    }
    serde_json::to_writer(std::io::stdout(), &out).map_err(|error| rootcause::report!(error))?;
    Ok(())
}

fn run(person: &Person, messages: &[MailboxMessage], limits: Limits) -> Result<Output, Report> {
    let mine_limits = MineLimits {
        agreement: limits.agreement,
        min_fires: limits.min_fires,
    };
    let mut times = Vec::with_capacity(TIMING_RUNS);
    let mut drawn = None;
    for _ in 0..TIMING_RUNS {
        let started = Instant::now();
        let month = mine::observe(messages, &[], person.now);
        let rules = mine::mine(&month, &mine_limits);
        let suggestions = rules
            .iter()
            .map(|rule| routine::routine(rule, &person.owner))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| rootcause::report!(error))?;
        times.push(started.elapsed().as_micros());
        drawn = Some((month, rules, suggestions));
    }
    times.sort_unstable();
    let micros = times.get(times.len() / 2).copied().unwrap_or_default();
    let Some((month, rules, suggestions)) = drawn else {
        return Err(rootcause::report!("no timing runs"));
    };
    let rules_out = rules
        .iter()
        .zip(&suggestions)
        .map(|(rule, suggestion)| Rule {
            kind: rule.act.kind(),
            title: suggestion.title.clone(),
            reason: suggestion.reason.clone(),
            senders: keys(rule),
            names: rule.senders.iter().map(|(_, name)| name.clone()).collect(),
            knobs: knobs(&suggestion.routine.task),
            fires: rule.replay.fires,
            agreed: rule.replay.agreed,
            examples: rule.replay.examples.clone(),
            fired: fired(rule, &month),
        })
        .collect();

    let before: Vec<MailboxMessage> = messages
        .iter()
        .filter(|message| message.at.is_some_and(|at| at < person.split))
        .cloned()
        .collect();
    let train = mine::mine(&mine::observe(&before, &[], person.split), &mine_limits);
    let (_, after) = month.split(person.split);
    let heldout = train
        .iter()
        .map(|rule| {
            let test = mine::replay(rule, &after);
            Ok(Heldout {
                kind: rule.act.kind(),
                title: routine::routine(rule, &person.owner)?.title,
                senders: keys(rule),
                train_fires: rule.replay.fires,
                train_agreed: rule.replay.agreed,
                test_fires: test.fires,
                test_agreed: test.agreed,
            })
        })
        .collect::<Result<Vec<_>, serde_json::Error>>()
        .map_err(|error| rootcause::report!(error))?;
    Ok(Output {
        person: person.id.clone(),
        limits,
        observed: month.observed.len(),
        days: month.days,
        micros,
        rules: rules_out,
        heldout,
    })
}

fn mailbox(message: &Message) -> MailboxMessage {
    MailboxMessage {
        inbox: message.inbox.clone(),
        thread: message.thread.clone(),
        macro_thread: None,
        from: message.from.as_ref().map(|from| Sender {
            name: from.name.clone(),
            address: from.address.clone(),
        }),
        to: message.to.clone(),
        subject: message.subject.clone(),
        labels: message.labels.clone(),
        at: Some(message.at),
    }
}

fn keys(rule: &mine::MinedRule) -> Vec<String> {
    rule.senders
        .iter()
        .map(|(key, _)| key.as_knob().to_owned())
        .collect()
}

fn knobs(task: &Value) -> Map<String, Value> {
    serde_json::from_value::<RoutineProgram>(task.clone())
        .ok()
        .and_then(|program| {
            program.steps.into_iter().find_map(|step| match step {
                Step::Code(step) => Some(step.knob_values()),
                Step::Agent(_) => None,
            })
        })
        .unwrap_or_default()
}

fn fired(rule: &mine::MinedRule, month: &Month) -> Vec<Fired> {
    month
        .observed
        .iter()
        .filter(|message| rule.fires_on(&message.from.address))
        .map(|message| Fired {
            from: message.from.address.clone(),
            subject: message.subject.clone(),
            at: message.at,
        })
        .collect()
}
