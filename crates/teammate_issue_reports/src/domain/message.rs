//! What engineers read: a report as a Macro Markdown message.

use macro_env::Environment;

use super::models::{IssueReport, TraceId};

/// Where a trace id opens in Datadog, where every service and teammate
/// sends its traces.
pub const DATADOG_TRACE_URL: &str = "https://us5.datadoghq.com/apm/trace/";

/// A thread's first message: the whole report.
pub fn root_message(report: &IssueReport) -> String {
    let priority = if report.category.is_macro() {
        ""
    } else {
        "Low priority · "
    };
    let mut lines = vec![
        format!(
            "**{priority}{}** · {} (team `{}`) · {}",
            report.category.label(),
            plain(&report.agent_name),
            report.team_id,
            environment(report.environment),
        ),
        format!("> {}", plain(&report.summary)),
        String::new(),
        format!("**Doing:** {}", plain(&report.what_i_was_doing)),
        format!("**Tried:** {}", plain(&report.what_i_tried)),
    ];
    let mut facts = Vec::new();
    if let Some(capability) = &report.capability {
        facts.push(format!("**Capability:** `{capability}`"));
    }
    if let Some(version) = &report.runtime_version {
        facts.push(format!("**Runtime:** `{version}`"));
    }
    if let Some(wake) = report.wake_id {
        facts.push(format!("**Wake:** `{wake}`"));
    }
    if !facts.is_empty() {
        lines.push(facts.join(" · "));
    }
    if let Some(trace) = &report.trace_id {
        lines.push(trace_line(trace));
    }
    lines.join("\n")
}

/// A reply counting another report of the thread's problem.
pub fn repeat_message(report: &IssueReport, reports: u32) -> String {
    let mut lines = vec![format!(
        "Reported again ({reports} times in a day): {}",
        plain(&report.summary)
    )];
    if let Some(trace) = &report.trace_id {
        lines.push(trace_line(trace));
    }
    lines.join("\n")
}

fn trace_line(trace: &TraceId) -> String {
    format!(
        "**Trace:** [{}]({DATADOG_TRACE_URL}{})",
        trace.as_str(),
        trace.as_str()
    )
}

fn environment(environment: Environment) -> &'static str {
    match environment {
        Environment::Production => "prod",
        Environment::Develop => "dev",
        Environment::Local => "local",
    }
}

/// The teammate's text, on one line, with angle brackets swapped for look-alikes
/// so it can't carry a mention tag or other markup that would ping people.
fn plain(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('<', "‹")
        .replace('>', "›")
}
