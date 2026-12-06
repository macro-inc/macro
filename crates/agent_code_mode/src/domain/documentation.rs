//! Bounded SDK documentation selection through the shared cognition service.
use cognition::domain::{Answer, BatchedOutcome, Cognition, RoutingRequest, decide_in_batches};
use macro_user_id::user_id::MacroUserIdStr;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[cfg(test)]
mod eval;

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
    /// Parallel Jev calls made, 32 entities per call.
    batches: usize,
}

impl Ranking<'_> {
    fn nothing(status: SelectionStatus) -> Self {
        Self {
            entities: Vec::new(),
            status,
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
const ROUTED_DOCUMENTATION_BYTES: usize = 48 * 1024;

/// The sections of the first four of `ranked` that fit `budget` with
/// `counted` bytes already spent, and their names: each index, with its guide
/// under [`Guidance::Selected`]. A guide's attached skill follows it without
/// counting against `budget`.
fn routed_sections<'a>(
    ranked: impl IntoIterator<Item = &'a SdkDocumentation>,
    guidance: Guidance,
    mut counted: usize,
    budget: usize,
) -> (Vec<String>, Vec<&'a str>) {
    let mut sections = Vec::new();
    let mut names = Vec::new();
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
        if counted + section.len() <= budget {
            counted += section.len();
            if let (Some(_), Some(skill)) = (guide, attached_skill(&doc.name, GuideHost::Code)) {
                section.push_str(&format!("\n{skill}\n"));
            }
            sections.push(section);
            names.push(doc.name.as_str());
        }
    }
    (sections, names)
}

/// Load the entities a request needs, ranked by Jev, at most four: their
/// indexes, and with [`Guidance::Selected`] their guidance too, each guide
/// followed by its attached skill. Failures retain the compact catalog. The
/// byte cap bounds prompt growth and leaves out an attached skill; it is not
/// an exact tokenizer count.
#[tracing::instrument(skip_all, fields(guidance = ?guidance, batches = tracing::field::Empty, selected = tracing::field::Empty, bytes = tracing::field::Empty, selection_status = tracing::field::Empty, selected_entities = tracing::field::Empty))]
pub async fn select_documentation(
    user: &MacroUserIdStr<'static>,
    request: RoutingRequest<'_>,
    cognition: Option<&Arc<dyn Cognition>>,
    guidance: Guidance,
    cancel: &CancellationToken,
) -> SelectedDocumentation {
    let docs = sdk_documentation();
    let mut catalog = String::from(
        "Use the real Macro SDK in ExecuteCode. Entity indexes below list each class, method and type by symbol, with method signatures. Read the symbols a program needs with ReadCodeDocs for their parameters, options and return types, all together in one call, unless their reference is already in context. Use DescribeCodeTools for the index of an entity not loaded here.\nAvailable entities:\n",
    );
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
    let (entities, selected_entities) = routed_sections(
        ranking.entities,
        guidance,
        SDK_OPEN.len() + catalog.len(),
        ROUTED_DOCUMENTATION_BYTES,
    );
    let bytes = SDK_OPEN.len() + catalog.len() + entities.iter().map(String::len).sum::<usize>();
    let span = tracing::Span::current();
    span.record("batches", ranking.batches);
    span.record("selected", selected_entities.len());
    span.record("selected_entities", selected_entities.join(","));
    span.record("bytes", bytes);
    span.record("selection_status", ranking.status.as_str());
    tracing::debug!(
        elapsed_ms = started.elapsed().as_millis() as u64,
        selected = selected_entities.len(),
        bytes,
        "selected SDK documentation"
    );
    SelectedDocumentation {
        catalog: Some(catalog),
        entities,
    }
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
