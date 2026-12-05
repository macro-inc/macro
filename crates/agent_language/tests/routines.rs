//! Option types whose fields hold SDK objects (`RoutineOptions`): the
//! compose-routines skill's program and the inline form both analyze
//! against the table generated from this build's SDK.

use std::collections::BTreeSet;

use agent_language::{ErrorCode, analyze};

const SKILL: &str = include_str!("../../system_skills/src/compose_routines/instructions.md");

/// The skill's example program, as it is written there.
fn skill_program() -> String {
    let start = SKILL.find("```typescript\n").unwrap() + "```typescript\n".len();
    let end = start + SKILL[start..].find("\n```").unwrap();
    SKILL[start..end].to_string()
}

fn keys(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|key| key.to_string()).collect()
}

fn codes(src: &str) -> Vec<ErrorCode> {
    match analyze(src, sdk_catalog::embedded().unwrap()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.iter().map(|d| d.code).collect(),
    }
}

#[test]
fn the_skill_program_analyzes_without_its_type_import() {
    let program = skill_program();
    let without_import: String = program
        .lines()
        .filter(|line| !line.starts_with("import type"))
        .map(|line| format!("{line}\n"))
        .collect();

    let analysis = match analyze(&without_import, sdk_catalog::embedded().unwrap()) {
        Ok(analysis) => analysis,
        Err(diagnostics) => {
            let rendered: Vec<String> = diagnostics
                .iter()
                .map(|d| d.render(&without_import))
                .collect();
            panic!("refused:\n{}", rendered.join("\n"));
        }
    };

    assert_eq!(
        analysis.methods,
        keys(&[
            "Channel.name",
            "channels.search",
            "routines.check",
            "routines.create"
        ])
    );
    assert_eq!(analysis.free, keys(&["Routine.webUrl"]));
}

#[test]
fn the_skill_program_as_written_is_refused_for_its_import() {
    // The language has no imports (Q10); SDK type names are ambient.
    assert_eq!(codes(&skill_program()), vec![ErrorCode::Import]);
}

const INLINE: &str = "export async function main({ macro }: CodeContext) {
  const feedback = macro.channels.byId('c-1');
  const triage = macro.channels.byId('c-2');
  const saved = await macro.routines.create({
    name: 'Bugs in triage',
    trigger: {
      type: 'events',
      filters: [{ events: ['channel.message_posted'], entities: [{ type: 'channel', entity: feedback }], condition: 'A bug?' }],
    },
    steps: [
      {
        type: 'code',
        title: 'Post',
        summary: 'Posts it.',
        knobs: [{ type: 'entity', name: 'channel', label: 'Channel', entity_types: ['channel'], value: { type: 'channel', entity: triage } }],
        sentence: 'Post in {channel}.',
        source: 'export async function main() { return {}; }',
      },
    ],
  });
  return { data: { id: saved.id } };
}
";

#[test]
fn the_inline_literal_form_analyzes() {
    let analysis = analyze(INLINE, sdk_catalog::embedded().unwrap()).unwrap();
    assert_eq!(analysis.methods, keys(&["routines.create"]));
}

#[test]
fn an_annotated_option_type_is_checked_field_by_field() {
    let annotated = |trigger: &str, step: &str| {
        format!(
            "export async function main({{ macro }}: CodeContext) {{
  const feedback = macro.channels.byId('c-1');
  const routine: RoutineOptions = {{ name: 'r', trigger: {trigger}, steps: [{step}] }};
  const saved = await macro.routines.create(routine);
  const filters = routine.trigger.filters;
  return {{ data: {{ id: saved.id }} }};
}}
"
        )
    };
    let events = "{ type: 'events', filters: [{ events: ['x'], entities: [{ type: 'channel', entity: feedback }] }] }";
    let code = "{ type: 'code', title: 't', summary: 's', sentence: 'x', source: 'y', knobs: [] }";

    assert_eq!(codes(&annotated(events, code)), Vec::<ErrorCode>::new());

    // A handle's place holds a handle, never an id.
    let by_id = "{ type: 'events', filters: [{ events: ['x'], entities: [{ type: 'channel', entity: 'c-1' }] }] }";
    assert_eq!(codes(&annotated(by_id, code)), vec![ErrorCode::Mixed]);

    // A function never goes into an option object.
    let with_function =
        "{ type: 'code', title: 't', summary: 's', sentence: 'x', source: () => 'y', knobs: [] }";
    assert_eq!(
        codes(&annotated(events, with_function)),
        vec![ErrorCode::Fn]
    );
}

#[test]
fn a_handle_read_back_from_an_option_object_reports_every_class_it_may_be() {
    let src = "export async function main({ macro }: CodeContext) {
  const feedback = macro.channels.byId('c-1');
  const routine: RoutineOptions = {
    name: 'r',
    trigger: { type: 'events', filters: [{ events: ['x'], entities: [{ type: 'channel', entity: feedback }] }] },
    steps: [],
  };
  const [first] = routine.trigger.filters;
  const [reference] = first.entities;
  const url = reference.entity.webUrl();
  return { data: { url } };
}
";
    let analysis = analyze(src, sdk_catalog::embedded().unwrap()).unwrap();
    assert!(
        analysis.free.contains("Channel.webUrl"),
        "{:?}",
        analysis.free
    );
    assert!(
        analysis.free.contains("Document.webUrl"),
        "{:?}",
        analysis.free
    );
}

#[test]
fn only_what_the_sdk_takes_goes_where_the_table_says_opaque() {
    // A knob's `value` is data for one knob type and a handle for another,
    // so the table reads it as opaque: anything an SDK method takes fits,
    // a promise does not.
    let knob = |value: &str| {
        format!(
            "export async function main({{ macro }}: CodeContext) {{
  const triage = macro.channels.byId('c-2');
  const routine: RoutineOptions = {{
    name: 'r',
    trigger: {{ type: 'once', at: '2027-01-01' }},
    steps: [{{ type: 'code', title: 't', summary: 's', sentence: 'x', source: 'y', knobs: [{{ type: 'entity', name: 'c', label: 'C', value: {value} }}] }}],
  }};
  await macro.routines.create(routine);
  return {{ data: null }};
}}
"
        )
    };
    assert_eq!(
        codes(&knob("{ type: 'channel', entity: triage }")),
        Vec::<ErrorCode>::new()
    );
    assert_eq!(codes(&knob("'text'")), Vec::<ErrorCode>::new());
    assert_eq!(codes(&knob("triage.name()")), vec![ErrorCode::Mixed]);
}
