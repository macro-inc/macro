//! Bounded SDK documentation selection through the shared cognition service.
use cognition_core::{Answer, BatchedOutcome, Cognition, RoutingRequest, decide_in_batches};
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// One SDK entity, generated from the real SDK by TypeDoc.
#[derive(Clone, Deserialize, Serialize, JsonSchema)]
pub struct SdkDocumentation {
    /// SDK namespace.
    pub name: String,
    /// When to use the entity: its `@routing` sentence, "Use when …; not …".
    pub description: String,
    /// How this area of Macro works: the entity's `@agent` guidance, when it
    /// has some; omitted in a compact catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<String>,
    /// Every class, method and type the entity declares, one line each and
    /// named by the symbol `ReadCodeDocs` reads; omitted in a compact catalog.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<String>,
}

/// Where a turn's area guidance lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guidance {
    /// Every area's guidance is in the prompt already ([`inline_guides`]), so
    /// selected entities bring only their index.
    Inline,
    /// Selected entities bring their guidance with their index.
    Selected,
}

/// The SDK reference as generated: an index per entity, and each symbol's own
/// reference by name (`Task`, `Task.update`, `storage.Message`).
#[derive(Deserialize)]
struct Generated {
    entities: Vec<SdkDocumentation>,
    symbols: HashMap<String, String>,
}

static GENERATED: LazyLock<Generated> = LazyLock::new(|| {
    serde_json::from_str(code_mode_assets::DOCUMENTATION)
        .expect("generated SDK documentation is valid")
});

/// The system skill that comes with an entity's guidance, so a session that
/// reads how an area works also reads how to do its main job there, without
/// having to find the skill: how to write a routine. Code mode carries the
/// skill's code form; direct hosts carry its routine-tools form. No byte
/// budget counts it: it has a fixed size and comes only with the routines
/// guide, which routed guidance gives a session that needs it and inline
/// guides give every session.
fn attached_skill(entity: &str, host: GuideHost) -> Option<&'static str> {
    use system_skills::compose_routines;
    static CODE: LazyLock<String> = LazyLock::new(|| compose_routines::CODE.to_string());
    static DIRECT: LazyLock<String> = LazyLock::new(|| compose_routines::DIRECT.to_string());
    (entity == ROUTINES_ENTITY).then(|| match host {
        GuideHost::Code => CODE.as_str(),
        GuideHost::Direct => DIRECT.as_str(),
    })
}

/// The entity whose guidance carries the Compose Routines skill.
const ROUTINES_ENTITY: &str = "routines";

/// An entity's guide followed by the system skill attached to it, as `host`
/// carries it.
fn guide_with_skill(doc: &SdkDocumentation, host: GuideHost) -> Option<String> {
    match (doc.guide.as_deref(), attached_skill(&doc.name, host)) {
        (Some(guide), Some(skill)) => Some(format!("{guide}\n\n{skill}")),
        (guide, skill) => guide.or(skill).map(str::to_owned),
    }
}

/// `doc` as code mode hands it to a session in a `DescribeCodeTools` result:
/// its guide followed by the system skill attached to it.
pub fn with_attached_skill(doc: &SdkDocumentation) -> SdkDocumentation {
    SdkDocumentation {
        guide: guide_with_skill(doc, GuideHost::Code),
        ..doc.clone()
    }
}

/// The bytes of `doc`'s index and guide.
fn documentation_size(doc: &SdkDocumentation) -> usize {
    doc.index.as_ref().map_or(0, String::len) + doc.guide.as_ref().map_or(0, String::len)
}

/// Every SDK entity with its index and guide, supplied at build time. Byte
/// budgets count these; a session gets an entity's attached skill on top
/// ([`with_attached_skill`]).
pub fn sdk_documentation() -> &'static [SdkDocumentation] {
    &GENERATED.entities
}

/// The reference for one symbol an entity index or another reference names.
pub fn symbol_reference(symbol: &str) -> Option<&'static str> {
    GENERATED.symbols.get(symbol).map(String::as_str)
}

/// A compact reference for a prompt that always needs the same methods:
/// from each entity index, the header of every class or namespace that
/// declares one of `methods` (such as `EmailThread.messages`) with those
/// method lines, and the `Fields:` line of each class in `fields_of`. A
/// session given it needs no `ReadCodeDocs` call for these. Names the SDK
/// doesn't have are left out.
pub fn index_digest(methods: &[&str], fields_of: &[&str]) -> String {
    let mut digest = Vec::new();
    for index in sdk_documentation()
        .iter()
        .filter_map(|doc| doc.index.as_deref())
    {
        for section in index.split("\n### ").skip(1) {
            let mut lines = section.lines();
            let Some(header) = lines.next() else {
                continue;
            };
            let class = header.split(' ').next().unwrap_or(header);
            let mut kept = Vec::new();
            for line in lines {
                let symbol = line
                    .strip_prefix("- `")
                    .and_then(|rest| rest.split('`').next());
                if symbol.is_some_and(|symbol| methods.contains(&symbol))
                    || (line.starts_with("Fields:") && fields_of.contains(&class))
                {
                    kept.push(line);
                }
            }
            if !kept.is_empty() {
                digest.push(format!("### {header}"));
                digest.extend(kept.into_iter().map(str::to_owned));
            }
        }
    }
    digest.join("\n")
}

/// One entity's `@agent` guidance as the SDK declares it, without an attached
/// skill, for hosts that carry a single area whole.
pub fn entity_guide(name: &str) -> Option<&'static str> {
    sdk_documentation()
        .iter()
        .find(|doc| doc.name == name)
        .and_then(|doc| doc.guide.as_deref())
}

/// The entity whose guidance is searching across the workspace.
const SEARCH_ENTITY: &str = "search";

/// How to search across the workspace in code: the `search` entity's guidance,
/// also the `search` guide topic.
pub fn search_guide() -> &'static str {
    entity_guide(SEARCH_ENTITY).unwrap_or_default()
}

/// The areas MCP clients write into and must know the rules of before the
/// first call: database tables, CRM pipelines and document content.
const MCP_GUIDES: [&str; 3] = ["databases", "crm", "documents"];

/// The guidance external MCP clients get in the server instructions.
pub fn mcp_guides() -> &'static str {
    static MCP: LazyLock<String> = LazyLock::new(|| {
        MCP_GUIDES
            .iter()
            .filter_map(|name| {
                entity_guide(name).map(|guide| format!("\n# Macro {name}\n{guide}\n"))
            })
            .collect()
    });
    &MCP
}

/// Which prompt carries the area guidance inline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuideHost {
    /// A code-mode agent session: every area.
    Code,
    /// A host whose tools run directly: the areas whose guidance does not
    /// depend on calling the SDK.
    Direct,
}

/// Entities whose guidance is about calling the SDK, which direct-tool hosts
/// cannot do; those hosts keep their own tool guidance for them.
const SDK_ONLY_GUIDES: [&str; 2] = ["agentSessions", "tasks"];

/// Every area's guidance as one prompt section, for prompts that do not route
/// entities per turn. The search guide stays a `DescribeCodeTools` topic, as
/// it is SDK how-to rather than how an area works. Each guide comes with its
/// attached skill, in the form that host can follow.
pub fn inline_guides(host: GuideHost) -> &'static str {
    fn render(host: GuideHost) -> String {
        sdk_documentation()
            .iter()
            .filter(|doc| doc.name != SEARCH_ENTITY)
            .filter(|doc| host == GuideHost::Code || !SDK_ONLY_GUIDES.contains(&doc.name.as_str()))
            .filter_map(|doc| {
                guide_with_skill(doc, host)
                    .map(|guide| format!("\n# Macro {}\n{guide}\n", doc.name))
            })
            .collect()
    }
    static CODE: LazyLock<String> = LazyLock::new(|| render(GuideHost::Code));
    static DIRECT: LazyLock<String> = LazyLock::new(|| render(GuideHost::Direct));
    match host {
        GuideHost::Code => &CODE,
        GuideHost::Direct => &DIRECT,
    }
}

/// How the Jev relevance pass ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SelectionStatus {
    /// Jev ranked the catalog.
    Selected,
    /// No cognition service is configured.
    Unconfigured,
    /// The caller cancelled before Jev answered.
    Cancelled,
    /// Every Jev call failed.
    ProviderError,
    /// No Jev call answered before the deadline.
    Timeout,
}

impl SelectionStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Selected => "selected",
            Self::Unconfigured => "unconfigured",
            Self::Cancelled => "cancelled",
            Self::ProviderError => "provider_error",
            Self::Timeout => "timeout",
        }
    }
}

/// The entities Jev considers relevant, most relevant first.
struct Ranking<'a> {
    entities: Vec<&'a SdkDocumentation>,
    status: SelectionStatus,
    complete: bool,
    /// Parallel Jev calls made, 32 entities per call.
    batches: usize,
}

impl Ranking<'_> {
    fn nothing(status: SelectionStatus) -> Self {
        Self {
            entities: Vec::new(),
            status,
            complete: false,
            batches: 0,
        }
    }
}

/// Ask Jev which entities help with `request`, every entity in parallel calls
/// of 32. Entities whose call fails or misses the deadline are not ranked; the
/// rest still are.
async fn rank_entities<'a>(
    user: &MacroUserIdStr<'static>,
    request: RoutingRequest<'_>,
    docs: &'a [SdkDocumentation],
    cognition: Option<&Arc<dyn Cognition>>,
    deadline: Duration,
    cancel: &CancellationToken,
) -> Ranking<'a> {
    let Some(cognition) = cognition else {
        return Ranking::nothing(SelectionStatus::Unconfigured);
    };
    let input = request.decision_input("userRequest");
    let questions: Vec<String> = docs
        .iter()
        .map(|doc| {
            format!(
                "Would the SDK entity {} help with this request? {}",
                doc.name, doc.description
            )
        })
        .collect();
    let decision = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Ranking::nothing(SelectionStatus::Cancelled),
        decision = decide_in_batches(&input, &questions, deadline, |request| cognition.decide(user, request)) => decision,
    };

    let status = match decision.outcome() {
        BatchedOutcome::Answered => SelectionStatus::Selected,
        BatchedOutcome::TimedOut => SelectionStatus::Timeout,
        BatchedOutcome::Failed => SelectionStatus::ProviderError,
    };
    if status != SelectionStatus::Selected {
        return Ranking {
            batches: decision.batches,
            ..Ranking::nothing(status)
        };
    }

    let complete = decision
        .answers
        .iter()
        .all(|answer| matches!(answer, Answer::Probability(score) if (0.0..=1.0).contains(score)));
    let mut ranked: Vec<_> = docs
        .iter()
        .zip(decision.answers)
        .filter_map(|(doc, answer)| match answer {
            Answer::Probability(score) if score.is_finite() && score >= 0.5 => Some((score, doc)),
            Answer::Probability(_) | Answer::Failed | Answer::TimedOut => None,
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
    Ranking {
        entities: ranked.into_iter().map(|(_, doc)| doc).collect(),
        status: SelectionStatus::Selected,
        complete,
        batches: decision.batches,
    }
}

/// Opens the documentation a turn's request carries.
const SDK_OPEN: &str = "\n<macro_sdk>\n";
/// Closes it.
const SDK_CLOSE: &str = "</macro_sdk>\n";

/// The SDK documentation picked for a turn's request: the catalog every turn
/// carries, and one section per selected entity, its index (with its guide
/// and attached skill when it has them).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectedDocumentation {
    /// How to use the SDK, then every entity's description. `None` when the
    /// turn picks no documentation.
    pub catalog: Option<String>,
    /// The selected entities' sections, most relevant first.
    pub entities: Vec<String>,
}

impl SelectedDocumentation {
    /// Whether there is nothing to send.
    pub fn is_empty(&self) -> bool {
        self.catalog.is_none() && self.entities.is_empty()
    }

    /// The text the model reads: one `<macro_sdk>` block, or nothing when
    /// empty.
    pub fn render(&self) -> String {
        if self.is_empty() {
            return String::new();
        }
        let mut output = String::from(SDK_OPEN);
        output.push_str(self.catalog.as_deref().unwrap_or_default());
        for entity in &self.entities {
            output.push_str(entity);
        }
        output.push_str(SDK_CLOSE);
        output
    }
}

/// Budget for the SDK documentation in a routed prompt.
const ROUTED_DOCUMENTATION_BYTES: usize = 64 * 1024;

/// Minimum byte budget reserved for dynamically expanded symbol references so
/// large entity indexes/guides (e.g. email + calendar + channels) never starve
/// symbol references to zero.
const MIN_SYMBOL_REFERENCES_BYTES: usize = 16 * 1024;

/// Header introducing dynamically expanded symbol references from
/// [`GENERATED.symbols`] for Jev-selected entities.
const SYMBOL_REFERENCES_HEADER: &str =
    "\n### Symbol References (already loaded — do not re-read with ReadCodeDocs)\n";

/// Method name prefixes representing write, mutation, or admin/recovery actions
/// that should sort behind read/query methods when expanding namespace docs.
const WRITE_OR_ADMIN_PREFIXES: [&str; 16] = [
    "create", "update", "edit", "send", "post", "add", "delete", "block", "unblock", "remove",
    "recover", "transfer", "set", "upsert", "cancel", "archive",
];

/// Whether a [`GENERATED.symbols`] reference documents a data/union/interface
/// type (whose shape is not in the entity index), as opposed to a class or
/// method.
fn is_data_type_reference(reference: &str) -> bool {
    reference.starts_with("# Type Alias:") || reference.starts_with("# Interface:")
}

/// Extract TypeScript type/symbol identifiers from `text` in deterministic
/// order of first appearance, including both unqualified `PascalCase` names
/// (`TaskSummary`, `WorkspaceItem`, `WorkspaceEntry`) and namespace-qualified
/// `ns.PascalCase` names (`storage.CalendarOccurrence`, `calendar.CalendarAttendee`).
fn ts_type_symbols(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let is_ident_start = |b: u8| b.is_ascii_alphabetic() || b == b'_';
        let is_ident_char = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if !is_ident_start(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_ident_char(bytes[i]) {
            i += 1;
        }
        let first = &text[start..i];
        // Consume a single `.Member` qualifier when followed by an identifier.
        if i + 1 < bytes.len() && bytes[i] == b'.' && is_ident_start(bytes[i + 1]) {
            let dot = i;
            i += 1;
            while i < bytes.len() && is_ident_char(bytes[i]) {
                i += 1;
            }
            let second = &text[dot + 1..i];
            if first == "macro" {
                continue;
            }
            let first_lower_second_upper = first.as_bytes()[0].is_ascii_lowercase()
                && second.as_bytes()[0].is_ascii_uppercase();
            let first_upper = first.as_bytes()[0].is_ascii_uppercase();
            if first_lower_second_upper || first_upper {
                out.push(&text[start..i]);
            }
        } else if first.as_bytes()[0].is_ascii_uppercase() {
            out.push(first);
        }
    }
    out
}

/// Sort priority for a namespace method line: read/query methods taking
/// `options`/`opts` come first (their inline option fields aren't expanded in
/// the 1-line index), followed by other read/query methods, ahead of write or
/// admin/recovery methods.
fn namespace_method_priority(symbol: &str, line: &str) -> (u8, u8) {
    let method = symbol.split_once('.').map_or(symbol, |(_, method)| method);
    let signature = line.split('—').next().unwrap_or(line);
    let has_options = signature.contains("(options") || signature.contains("(opts");
    let is_write_or_admin = WRITE_OR_ADMIN_PREFIXES
        .iter()
        .any(|prefix| method.starts_with(prefix));
    (u8::from(is_write_or_admin), u8::from(!has_options))
}

/// Extract tiered candidate symbol names from one entity's generated `index`
/// (100% driven by TypeDoc output, zero hardcoded entity names):
/// - `data_types`: compact `# Type Alias:` / `# Interface:` types from
///   namespace method signatures, primary-class `Fields:` lines, `Types:` lines
///   (interleaved), then remaining `Fields:` lines
/// - `namespace_methods`: entry-point methods on `### FooNamespace (\`macro.foo\`)`,
///   prioritizing read/query methods (especially options-taking ones)
/// - `other_symbols`: remaining classes & methods declared in the index
fn index_symbol_tiers(index: &str) -> (Vec<&str>, Vec<&str>, Vec<&str>) {
    let sections: Vec<&str> = index.split("\n### ").skip(1).collect();

    // Classes referenced directly in `macro.*` namespace method signatures are
    // the entity's primary classes (e.g. `CalendarEvent` for `calendar`).
    let mut primary_classes: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for section in &sections {
        let mut lines = section.lines();
        let Some(header) = lines.next() else {
            continue;
        };
        if !header.contains("(`macro.") {
            continue;
        }
        for line in lines {
            if line.starts_with("- `") {
                let signature = line.split('—').next().unwrap_or(line);
                for sym in ts_type_symbols(signature) {
                    primary_classes.insert(sym);
                }
            }
        }
    }

    let mut ns_types = Vec::new();
    let mut primary_field_types = Vec::new();
    let mut decl_types = Vec::new();
    let mut other_field_types = Vec::new();
    let mut ns_methods: Vec<((u8, u8), usize, &str)> = Vec::new();
    let mut other_symbols = Vec::new();

    for section in &sections {
        let mut lines = section.lines();
        let Some(header) = lines.next() else {
            continue;
        };
        let is_namespace = header.contains("(`macro.");
        let class_name = header.split(' ').next().unwrap_or(header).trim();
        let is_primary = primary_classes.contains(class_name);
        if !class_name.is_empty() && !is_namespace {
            other_symbols.push(class_name);
        }
        for line in lines {
            if let Some(symbol) = line
                .strip_prefix("- `")
                .and_then(|rest| rest.split('`').next())
            {
                if is_namespace {
                    let priority = namespace_method_priority(symbol, line);
                    ns_methods.push((priority, ns_methods.len(), symbol));
                    let signature = line.split('—').next().unwrap_or(line);
                    for sym in ts_type_symbols(signature) {
                        if sym != symbol
                            && GENERATED
                                .symbols
                                .get(sym)
                                .is_some_and(|reference| is_data_type_reference(reference))
                        {
                            ns_types.push(sym);
                        }
                    }
                } else {
                    other_symbols.push(symbol);
                }
            } else if let Some(types_rest) = line.strip_prefix("Types:") {
                for sym in ts_type_symbols(types_rest) {
                    if GENERATED
                        .symbols
                        .get(sym)
                        .is_some_and(|reference| is_data_type_reference(reference))
                    {
                        decl_types.push(sym);
                    }
                }
            } else if let Some(fields_rest) = line.strip_prefix("Fields:") {
                let target = if is_primary {
                    &mut primary_field_types
                } else {
                    &mut other_field_types
                };
                for sym in ts_type_symbols(fields_rest) {
                    if GENERATED
                        .symbols
                        .get(sym)
                        .is_some_and(|reference| is_data_type_reference(reference))
                    {
                        target.push(sym);
                    }
                }
            }
        }
    }

    ns_methods.sort_by_key(|&(priority, order, _)| (priority, order));
    let namespace_methods = ns_methods.into_iter().map(|(_, _, sym)| sym).collect();

    let mut seen_types: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut data_types = Vec::new();
    for sym in round_robin(&[ns_types, primary_field_types, decl_types])
        .into_iter()
        .chain(other_field_types)
    {
        if seen_types.insert(sym) {
            data_types.push(sym);
        }
    }

    (data_types, namespace_methods, other_symbols)
}

/// Interleave per-entity candidate lists round-robin so every Jev-selected
/// entity gets fair share of the remaining documentation budget.
fn round_robin<'a>(per_entity: &[Vec<&'a str>]) -> Vec<&'a str> {
    let max_len = per_entity.iter().map(Vec::len).max().unwrap_or(0);
    let mut out = Vec::new();
    for idx in 0..max_len {
        for list in per_entity {
            if let Some(symbol) = list.get(idx) {
                out.push(*symbol);
            }
        }
    }
    out
}

/// Fill up to `budget` bytes with real symbol reference docs from
/// [`GENERATED.symbols`] for `selected` entities, returning the header and one
/// entry per symbol so multi-turn `SessionDocs` deduplicates per symbol:
/// 1. Compact data/union/interface types from `Namespace` signatures, primary
///    `Fields:` lines, and `Types:` declarations (capped at 45% of `budget` so
///    entry-point method docs are never starved)
/// 2. Prioritized namespace entry-point methods (`macro.<entity>.*`, read/query
///    options-taking methods first; capped at 80% of `budget`)
/// 3. Parameter/option/return data types newly discovered inside Pass 2 method
///    references (including qualified `storage.*`/`calendar.*`/`email.*` types)
///    plus any remaining Pass 1 data types
/// 4. Remaining namespace methods, classes, and method references
fn routed_symbol_references(selected: &[&SdkDocumentation], budget: usize) -> Vec<String> {
    if selected.is_empty() || budget <= SYMBOL_REFERENCES_HEADER.len() {
        return Vec::new();
    }

    let mut per_entity_types = Vec::with_capacity(selected.len());
    let mut per_entity_ns = Vec::with_capacity(selected.len());
    let mut per_entity_other = Vec::with_capacity(selected.len());
    for doc in selected {
        let Some(index) = doc.index.as_deref() else {
            continue;
        };
        let (types, ns, other) = index_symbol_tiers(index);
        per_entity_types.push(types);
        per_entity_ns.push(ns);
        per_entity_other.push(other);
    }

    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut blocks = vec![String::from(SYMBOL_REFERENCES_HEADER)];
    let mut used_bytes = SYMBOL_REFERENCES_HEADER.len();
    let mut referenced_from_ns: Vec<Vec<&str>> = vec![Vec::new(); per_entity_ns.len()];

    let mut try_append = |symbol: &'static str, reference: &'static str, cap: usize| -> bool {
        if seen.contains(symbol) {
            return false;
        }
        let block = format!("\n#### `{symbol}`\n{reference}\n");
        if used_bytes.saturating_add(block.len()) > cap {
            return false;
        }
        seen.insert(symbol);
        used_bytes += block.len();
        blocks.push(block);
        true
    };

    // Pass 1: Compact data/union/interface types round-robin (up to 45% of budget).
    let pass1_cap = (budget / 20 * 9).max(SYMBOL_REFERENCES_HEADER.len());
    for symbol in round_robin(&per_entity_types) {
        if let Some((key, reference)) = GENERATED.symbols.get_key_value(symbol) {
            try_append(key.as_str(), reference.as_str(), pass1_cap);
        }
    }

    // Pass 2: Prioritized namespace entry-point methods round-robin (up to 80% of budget).
    let pass2_cap = (budget / 5 * 4).max(pass1_cap);
    let max_ns = per_entity_ns.iter().map(Vec::len).max().unwrap_or(0);
    for idx in 0..max_ns {
        for (entity_idx, methods) in per_entity_ns.iter().enumerate() {
            let Some(&symbol) = methods.get(idx) else {
                continue;
            };
            let Some((key, reference)) = GENERATED.symbols.get_key_value(symbol) else {
                continue;
            };
            if try_append(key.as_str(), reference.as_str(), pass2_cap) {
                for linked in ts_type_symbols(reference) {
                    if GENERATED
                        .symbols
                        .get(linked)
                        .is_some_and(|r| is_data_type_reference(r))
                    {
                        referenced_from_ns[entity_idx].push(linked);
                    }
                }
            }
        }
    }

    // Pass 3: Data types discovered in Pass 2 method docs, then remaining Pass 1 types.
    for symbol in round_robin(&referenced_from_ns) {
        if let Some((key, reference)) = GENERATED.symbols.get_key_value(symbol) {
            try_append(key.as_str(), reference.as_str(), budget);
        }
    }
    for symbol in round_robin(&per_entity_types) {
        if let Some((key, reference)) = GENERATED.symbols.get_key_value(symbol) {
            try_append(key.as_str(), reference.as_str(), budget);
        }
    }

    // Pass 4: Remaining namespace methods, then remaining class and method references.
    for symbol in round_robin(&per_entity_ns) {
        if let Some((key, reference)) = GENERATED.symbols.get_key_value(symbol) {
            try_append(key.as_str(), reference.as_str(), budget);
        }
    }
    for symbol in round_robin(&per_entity_other) {
        if let Some((key, reference)) = GENERATED.symbols.get_key_value(symbol) {
            try_append(key.as_str(), reference.as_str(), budget);
        }
    }

    if blocks.len() > 1 { blocks } else { Vec::new() }
}

/// The sections of the first four of `ranked` that fit `entity_budget` with
/// `counted` bytes already spent, and their names: each index, with its guide
/// under [`Guidance::Selected`], followed by dynamically expanded symbol
/// references from [`GENERATED.symbols`] within `total_budget - counted`. A
/// guide's attached skill follows it without counting against either budget.
fn routed_sections<'a>(
    ranked: impl IntoIterator<Item = &'a SdkDocumentation>,
    guidance: Guidance,
    mut counted: usize,
    entity_budget: usize,
    total_budget: usize,
) -> (Vec<String>, Vec<&'a str>) {
    let mut sections = Vec::new();
    let mut names = Vec::new();
    let mut selected_docs = Vec::new();
    for doc in ranked.into_iter().take(4) {
        let Some(index) = doc.index.as_ref() else {
            continue;
        };
        let guide = match guidance {
            Guidance::Selected => doc.guide.as_deref(),
            Guidance::Inline => None,
        };
        let mut section = match guide {
            Some(guide) => format!("\n{index}\n{guide}\n"),
            None => format!("\n{index}"),
        };
        if counted + section.len() <= entity_budget {
            counted += section.len();
            if let (Some(_), Some(skill)) = (guide, attached_skill(&doc.name, GuideHost::Code)) {
                section.push_str(&format!("\n{skill}\n"));
            }
            sections.push(section);
            names.push(doc.name.as_str());
            selected_docs.push(doc);
        }
    }
    let remaining = total_budget.saturating_sub(counted);
    sections.extend(routed_symbol_references(&selected_docs, remaining));
    (sections, names)
}

const ROUTED_CATALOG: &str = "Use the real Macro SDK in ExecuteCode. Entity indexes and key symbol references for this task are ALREADY loaded below — go straight to ONE ExecuteCode call (batching independent reads with Promise.all(...)) whenever the methods and types you need are already shown here. Only call ReadCodeDocs for a specific symbol whose reference is NOT shown below, and only call DescribeCodeTools for an entity NOT loaded below.\nAvailable entities:\n";
const GUIDE_FIRST_CATALOG: &str = "Use the real Macro SDK in ExecuteCode. Go straight to one ExecuteCode call (batch independent reads with Promise.all(...)) whenever the methods and types you need are shown below. Use DescribeCodeTools for an entity whose index is missing, even if its area guide is present. Use ReadCodeDocs for a specific symbol whose reference is missing.\nAvailable entities:\n";

const AREA_GUIDANCE_HEADER: &str = "\n## SDK area guidance\n";

struct GuideFirstSections<'a> {
    sections: Vec<String>,
    indexed_entities: Vec<&'a str>,
    guide_count: usize,
    guide_bytes: usize,
}

enum GuideFirstFallback {
    IncompleteRanking,
    NoRelevantAreas,
    MandatoryGuidesOverBudget {
        guide_count: usize,
        guide_bytes: usize,
    },
}

fn guide_first_sections<'a>(
    ranking: &Ranking<'a>,
    catalog_bytes: usize,
) -> Result<GuideFirstSections<'a>, GuideFirstFallback> {
    if !ranking.complete {
        return Err(GuideFirstFallback::IncompleteRanking);
    }
    if ranking.entities.is_empty() {
        return Err(GuideFirstFallback::NoRelevantAreas);
    }

    // The area's rules (including attached skills) cover the full selection.
    // Large indexes or references can drop out without withholding those rules.
    let mut sections: Vec<_> = ranking
        .entities
        .iter()
        .filter_map(|doc| {
            guide_with_skill(doc, GuideHost::Code)
                .map(|guide| format!("\n# Macro {}\n{guide}\n", doc.name))
        })
        .collect();
    let guide_count = sections.len();
    if guide_count > 0 {
        sections.insert(0, AREA_GUIDANCE_HEADER.to_owned());
    }
    let guide_bytes = sections.iter().map(String::len).sum::<usize>();
    if catalog_bytes + guide_bytes > ROUTED_DOCUMENTATION_BYTES {
        return Err(GuideFirstFallback::MandatoryGuidesOverBudget {
            guide_count,
            guide_bytes,
        });
    }

    let (indexes_and_refs, indexed_entities) = routed_sections(
        ranking.entities.iter().copied(),
        Guidance::Inline,
        catalog_bytes + guide_bytes,
        ROUTED_DOCUMENTATION_BYTES - MIN_SYMBOL_REFERENCES_BYTES,
        ROUTED_DOCUMENTATION_BYTES,
    );
    sections.extend(indexes_and_refs);
    Ok(GuideFirstSections {
        sections,
        indexed_entities,
        guide_count,
        guide_bytes,
    })
}

/// Load the entities a request needs, ranked by Jev, at most four: their
/// indexes, and with [`Guidance::Selected`] their guidance too, each guide
/// followed by its attached skill, plus key symbol references from
/// [`GENERATED.symbols`] within the remaining byte budget. Failures retain the
/// compact catalog. The byte cap bounds prompt growth and leaves out an
/// attached skill; it is not an exact tokenizer count.
pub async fn select_documentation(
    user: &MacroUserIdStr<'static>,
    request: RoutingRequest<'_>,
    cognition: Option<&Arc<dyn Cognition>>,
    guidance: Guidance,
    cancel: &CancellationToken,
) -> SelectedDocumentation {
    select_documentation_with_policy(user, request, cognition, guidance, false, cancel)
        .await
        .0
}

/// Try routing area guidance for a fresh delegated turn that otherwise inlines
/// it. The caller must verify that the turn comes from the initial Delegate
/// action. Return the ordinary inline selection for replay and, if every
/// entity was scored and all required guides fit, an override for this turn.
pub async fn select_initial_delegate_documentation(
    user: &MacroUserIdStr<'static>,
    request: RoutingRequest<'_>,
    cognition: Option<&Arc<dyn Cognition>>,
    cancel: &CancellationToken,
) -> (SelectedDocumentation, Option<SelectedDocumentation>) {
    select_documentation_with_policy(user, request, cognition, Guidance::Inline, true, cancel).await
}

#[tracing::instrument(name = "select_documentation", skip_all, fields(guidance = tracing::field::Empty, batches = tracing::field::Empty, selected = tracing::field::Empty, bytes = tracing::field::Empty, selection_status = tracing::field::Empty, selection_complete = tracing::field::Empty, selected_entities = tracing::field::Empty, guidance_override = tracing::field::Empty, positive_areas = tracing::field::Empty, required_guides = tracing::field::Empty, required_guide_bytes = tracing::field::Empty))]
async fn select_documentation_with_policy(
    user: &MacroUserIdStr<'static>,
    request: RoutingRequest<'_>,
    cognition: Option<&Arc<dyn Cognition>>,
    guidance: Guidance,
    prefer_selected: bool,
    cancel: &CancellationToken,
) -> (SelectedDocumentation, Option<SelectedDocumentation>) {
    let docs = sdk_documentation();
    let mut catalog = String::new();
    for doc in docs {
        catalog.push_str(&format!("{}: {}\n", doc.name, doc.description));
    }
    let started = tokio::time::Instant::now();
    let ranking = rank_entities(
        user,
        request,
        docs,
        cognition,
        Duration::from_millis(1000),
        cancel,
    )
    .await;
    let catalog_bytes = SDK_OPEN.len() + ROUTED_CATALOG.len() + catalog.len() + SDK_CLOSE.len();
    let override_catalog_bytes =
        SDK_OPEN.len() + GUIDE_FIRST_CATALOG.len() + catalog.len() + SDK_CLOSE.len();
    let span = tracing::Span::current();
    let mut selected = None;
    if prefer_selected {
        span.record("positive_areas", ranking.entities.len());
        match guide_first_sections(&ranking, override_catalog_bytes) {
            Ok(plan) => {
                span.record("guidance_override", "selected");
                span.record("required_guides", plan.guide_count);
                span.record("required_guide_bytes", plan.guide_bytes);
                selected = Some(plan);
            }
            Err(GuideFirstFallback::IncompleteRanking) => {
                span.record("guidance_override", "incomplete_ranking");
            }
            Err(GuideFirstFallback::NoRelevantAreas) => {
                span.record("guidance_override", "no_relevant_areas");
            }
            Err(GuideFirstFallback::MandatoryGuidesOverBudget {
                guide_count,
                guide_bytes,
            }) => {
                span.record("guidance_override", "mandatory_guides_over_budget");
                span.record("required_guides", guide_count);
                span.record("required_guide_bytes", guide_bytes);
            }
        }
    }
    let (entities, selected_entities) = routed_sections(
        ranking.entities.iter().copied(),
        guidance,
        catalog_bytes,
        ROUTED_DOCUMENTATION_BYTES - MIN_SYMBOL_REFERENCES_BYTES,
        ROUTED_DOCUMENTATION_BYTES,
    );
    let (sent_entities, sent_names, sent_guidance, sent_catalog_bytes) = match &selected {
        Some(plan) => (
            &plan.sections,
            &plan.indexed_entities,
            Guidance::Selected,
            override_catalog_bytes,
        ),
        None => (&entities, &selected_entities, guidance, catalog_bytes),
    };
    let bytes = sent_catalog_bytes + sent_entities.iter().map(String::len).sum::<usize>();
    span.record("guidance", tracing::field::debug(sent_guidance));
    span.record("batches", ranking.batches);
    span.record("selected", sent_names.len());
    span.record("selected_entities", sent_names.join(","));
    span.record("bytes", bytes);
    span.record("selection_status", ranking.status.as_str());
    if prefer_selected {
        span.record("selection_complete", ranking.complete);
    }
    tracing::debug!(
        elapsed_ms = started.elapsed().as_millis() as u64,
        selected = sent_names.len(),
        bytes,
        "selected SDK documentation"
    );
    let selected = selected.map(|plan| SelectedDocumentation {
        catalog: Some(format!("{GUIDE_FIRST_CATALOG}{catalog}")),
        entities: plan.sections,
    });
    (
        SelectedDocumentation {
            catalog: Some(format!("{ROUTED_CATALOG}{catalog}")),
            entities,
        },
        selected,
    )
}

/// Budget for one documentation tool result. Claude Code moved an 87K
/// character response out of context into a file; reference Markdown tokenizes
/// densely, so stay well below that.
const DOCUMENTATION_BYTES: usize = 32 * 1024;

/// Every SDK entity Jev considers relevant to a described task.
#[derive(Clone, Serialize, JsonSchema)]
pub struct TaskDocumentation {
    /// How selection ended; anything but selected means no entity was chosen.
    pub status: SelectionStatus,
    /// Relevant entities, most relevant first, each with its index.
    pub entities: Vec<SdkDocumentation>,
    /// Relevant entities left out for size; request them by name.
    pub omitted: Vec<String>,
}

/// Select entity indexes for a task the agent describes, for clients that
/// never show the server the user's request. The budget counts each
/// entity's index and guide; its attached skill comes on top.
#[tracing::instrument(name = "code_mode.task_documentation", skip_all, fields(batches = tracing::field::Empty, selected = tracing::field::Empty, omitted = tracing::field::Empty, bytes = tracing::field::Empty, selection_status = tracing::field::Empty, selected_entities = tracing::field::Empty))]
pub async fn documentation_for_task(
    user: &MacroUserIdStr<'static>,
    task: &str,
    cognition: Option<&Arc<dyn Cognition>>,
    cancel: &CancellationToken,
) -> TaskDocumentation {
    let docs = sdk_documentation();
    // The agent is waiting on this call, unlike the per-turn prompt path.
    let ranking = rank_entities(
        user,
        RoutingRequest {
            latest: task,
            previous: None,
        },
        docs,
        cognition,
        Duration::from_secs(5),
        cancel,
    )
    .await;
    let (entities, omitted) = task_entities(ranking.entities, DOCUMENTATION_BYTES);
    let span = tracing::Span::current();
    span.record("batches", ranking.batches);
    span.record("selected", entities.len());
    span.record("omitted", omitted.len());
    // What the result holds, the attached skill included, like the routed
    // prompt's `bytes`.
    span.record(
        "bytes",
        entities.iter().map(documentation_size).sum::<usize>(),
    );
    span.record("selection_status", ranking.status.as_str());
    span.record(
        "selected_entities",
        entities
            .iter()
            .map(|doc| doc.name.as_str())
            .collect::<Vec<_>>()
            .join(","),
    );
    TaskDocumentation {
        status: ranking.status,
        entities,
        omitted,
    }
}

/// The entities of `ranked` whose index and guide fit `budget`, each with
/// its attached skill on top, and the names of those left out.
fn task_entities<'a>(
    ranked: impl IntoIterator<Item = &'a SdkDocumentation>,
    budget: usize,
) -> (Vec<SdkDocumentation>, Vec<String>) {
    let mut bytes = 0;
    let mut entities = Vec::new();
    let mut omitted = Vec::new();
    for doc in ranked {
        let size = documentation_size(doc);
        if bytes + size <= budget {
            bytes += size;
            entities.push(with_attached_skill(doc));
        } else {
            omitted.push(doc.name.clone());
        }
    }
    (entities, omitted)
}

/// One symbol's reference.
#[derive(Clone, Serialize, JsonSchema)]
pub struct SymbolReference {
    /// The symbol as requested.
    pub symbol: String,
    /// Its TypeDoc reference; symbols it names in backticks can be read too.
    pub reference: String,
}

/// The references for requested symbols, within one result's budget.
#[derive(Clone, Serialize, JsonSchema)]
pub struct SymbolReferences {
    /// References in request order.
    pub references: Vec<SymbolReference>,
    /// Requested symbols left out for size; request them again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub omitted: Vec<String>,
    /// Requested symbols no index or reference names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown: Vec<String>,
}

/// The references for `symbols`, in order, until they fill the budget.
#[tracing::instrument(name = "code_mode.read_symbols", skip_all, fields(requested = symbols.len(), read = tracing::field::Empty, unknown = tracing::field::Empty, bytes = tracing::field::Empty))]
pub fn read_symbols(symbols: &[String]) -> SymbolReferences {
    let mut bytes = 0;
    let mut result = SymbolReferences {
        references: Vec::new(),
        omitted: Vec::new(),
        unknown: Vec::new(),
    };
    for symbol in symbols {
        let Some(reference) = symbol_reference(symbol.trim()) else {
            result.unknown.push(symbol.clone());
            continue;
        };
        // The first reference is always returned; none is larger than the budget.
        if !result.references.is_empty() && bytes + reference.len() > DOCUMENTATION_BYTES {
            result.omitted.push(symbol.clone());
            continue;
        }
        bytes += reference.len();
        result.references.push(SymbolReference {
            symbol: symbol.clone(),
            reference: reference.to_owned(),
        });
    }
    let span = tracing::Span::current();
    span.record("read", result.references.len());
    span.record("unknown", result.unknown.len());
    span.record("bytes", bytes);
    result
}

#[cfg(test)]
mod test;
