use super::*;

#[test]
fn sdk_members_lists_a_namespaces_public_members() {
    let members = sdk_members("SearchNamespace").unwrap();
    assert!(
        members.contains(&"page") && members.contains(&"all"),
        "{members:?}"
    );
    assert!(!members.contains(&"client") && !members.contains(&"request"));
    let suggestion = sdk_members("Suggestion").unwrap();
    assert!(suggestion.contains(&"title") && suggestion.contains(&"rewrite"));
    assert_eq!(sdk_members("NoSuchType"), None);
    // Inherited members come after the type's own.
    let task = sdk_members("Task").unwrap();
    let document = sdk_members("Document").unwrap();
    assert!(
        document.iter().all(|member| task.contains(member)),
        "{task:?}"
    );
}

#[test]
fn sdk_members_extracts_object_literal_and_generic_type_aliases() {
    let occurrence = sdk_members("CalendarOccurrence").unwrap();
    assert!(
        occurrence.contains(&"eventId")
            && occurrence.contains(&"occurrenceKey")
            && occurrence.contains(&"time"),
        "{occurrence:?}"
    );

    let attendee = sdk_members("CalendarAttendee").unwrap();
    assert!(
        attendee.contains(&"email")
            && attendee.contains(&"displayName")
            && attendee.contains(&"responseStatus"),
        "{attendee:?}"
    );

    let workspace_entry = sdk_members("WorkspaceEntry").unwrap();
    assert_eq!(
        workspace_entry,
        vec!["type", "id", "entity", "snapshot", "tags"]
    );

    // Single-line object-literal type alias extracts its own properties without
    // bleeding into following declarations in the same `.d.ts` file.
    let workspace_tag = sdk_members("WorkspaceTag").unwrap();
    assert_eq!(workspace_tag, vec!["label", "scope"]);

    // An SDK class keeps priority over a generated DTO type alias of the same name.
    let calendar_event = sdk_members("CalendarEvent").unwrap();
    assert!(calendar_event.contains(&"update"), "{calendar_event:?}");

    // String-literal unions are not object types.
    assert_eq!(sdk_members("SearchType"), None);
}

#[test]
fn sdk_string_literals_lists_a_string_union_aliases_values() {
    // The SDK's own `SearchType`, not the generated harness type of that name.
    assert_eq!(
        sdk_string_literals("SearchType").unwrap(),
        vec![
            "document",
            "email",
            "channel",
            "project",
            "call",
            "calendar_event",
            "agent_session",
            "chat",
            "company"
        ]
    );
    assert_eq!(
        sdk_string_literals("SortDirection").unwrap(),
        vec!["ascending", "descending"]
    );
    // Generated with double quotes.
    assert!(sdk_string_literals("RunStatus").is_some());
    assert_eq!(sdk_string_literals("SearchNamespace"), None);
    assert_eq!(sdk_string_literals("NoSuchType"), None);
}

#[test]
fn sdk_root_export_says_how_the_root_exports_a_name() {
    // `export type { Channel }`, a multi-line `export { ConnectedApp, … }`,
    // `export declare class Macro` and a function in `export { msg, … }`.
    assert_eq!(sdk_root_export("Channel"), Some(RootExport::Type));
    assert_eq!(sdk_root_export("ConnectedTool"), Some(RootExport::Value));
    assert_eq!(sdk_root_export("Macro"), Some(RootExport::Value));
    assert_eq!(sdk_root_export("msg"), Some(RootExport::Value));
    assert_eq!(sdk_root_export("NoSuchType"), None);
    assert_eq!(sdk_root_export("type"), None);
}
