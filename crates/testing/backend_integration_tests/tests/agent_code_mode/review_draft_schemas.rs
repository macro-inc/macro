//! A code-mode review persists email and calendar drafts in the wire shape of
//! the SendEmail and CreateCalendarEvent tools, which decode them when the
//! user confirms. agent_code_mode_core keeps its own copy of those types
//! (core cannot depend on the tools' inbound crates), so a tool argument
//! change not mirrored there would make stored drafts fail to decode. The
//! JSON schemas of both sides must stay equal.

use schemars::{JsonSchema, schema_for};

fn assert_same_schema<Draft: JsonSchema, Tool: JsonSchema>() {
    let draft = serde_json::to_value(schema_for!(Draft)).expect("draft schema");
    let tool = serde_json::to_value(schema_for!(Tool)).expect("tool schema");
    assert_eq!(
        draft,
        tool,
        "{} drifted from {}: mirror the tool's change in agent_code_mode_core",
        std::any::type_name::<Draft>(),
        std::any::type_name::<Tool>()
    );
}

#[test]
fn email_drafts_match_the_send_email_tool() {
    use agent_code_mode_core::reviews as drafts;
    use email_inbound::toolset as tool;
    assert_same_schema::<drafts::EmailDraft, tool::SendEmail>();
    assert_same_schema::<drafts::EmailResult, tool::SendEmailResponse>();
    assert_same_schema::<drafts::EmailRecipient, tool::EmailRecipient>();
    assert_same_schema::<drafts::EmailAttachment, tool::EmailAttachment>();
}

#[test]
fn calendar_drafts_match_the_create_calendar_event_tool() {
    use agent_code_mode_core::reviews as drafts;
    use calendar_events_inbound::toolset as tool;
    assert_same_schema::<drafts::CalendarDraft, tool::CreateCalendarEvent>();
    assert_same_schema::<drafts::CalendarResult, tool::ToolCalendarEvent>();
    assert_same_schema::<drafts::EventTimeInput, tool::EventTimeInput>();
}
