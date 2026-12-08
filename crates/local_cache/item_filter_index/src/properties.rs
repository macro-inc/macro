//! Select-option and entity-reference filters shared by Soup and Mail.
//! Property snapshots are versioned independently of the immutable server capsules.

use super::*;
use predicate_index::{
    ExactFact, IndexDocument, IntegerFact, OptimisticUncertainty, SortKeyIndex, SortKeyIndexScope,
    SortKeyOption, SortKeyWalk, pack_sort_key,
};

/// Select-option posting for one property definition (status, priority or tags).
pub fn select_attribute(definition: Uuid) -> Token {
    Token::new(format!("property-select:{definition}")).expect("UUID attribute is bounded")
}

/// Entity-reference posting for one property definition (for example assignees).
pub fn entity_attribute(definition: Uuid) -> Token {
    Token::new(format!("property-entity:{definition}")).expect("UUID attribute is bounded")
}

/// Reverse ownership evidence for one normalized property row.
pub fn row_attribute(definition: Uuid) -> Token {
    Token::new(format!("property-row:{definition}")).expect("UUID attribute is bounded")
}

/// Sort fact holding a timed date value of one property definition, in UTC
/// microseconds.
pub fn date_instant_attribute(definition: Uuid) -> Token {
    Token::new(format!("property-date-at:{definition}")).expect("UUID attribute is bounded")
}

/// Sort fact holding a whole-day date value of one property definition: the
/// day's UTC midnight in microseconds. The server stores a date without a time
/// at UTC midnight and sorts it at midnight in the viewer's zone, so a reader
/// applies the viewer's offset (`predicate_index::SortKeyPrimary::Date`).
pub fn date_day_attribute(definition: Uuid) -> Token {
    Token::new(format!("property-date-day:{definition}")).expect("UUID attribute is bounded")
}

/// Microseconds in a day.
const DAY_MICROS: i64 = 24 * 60 * 60 * 1_000_000;
/// The value of a [`date_facts_marker`].
const DATE_FACTS_DERIVED: &str = "dates:1";

/// The date sort fact of one Date property value, by the server's rule
/// (`soup` outbound `property_date_expression`): a value without a time
/// (`hasTime` not true) held at exactly 00:00 UTC is a whole day, any other an
/// instant. `has_time` is `None` when the cached value does not say; a value
/// at midnight is then either, so it gives no fact (`Ok(None)`) and its
/// definition no [`date_facts_marker`], which keeps date sorts on it off the
/// local index. `Err` when `value` is not an RFC 3339 date-time.
pub fn date_sort_fact(
    definition: Uuid,
    value: &str,
    has_time: Option<bool>,
) -> Result<Option<IntegerFact>, InvalidDate> {
    let micros = chrono::DateTime::parse_from_rfc3339(value)
        .map_err(|_| InvalidDate)?
        .timestamp_micros();
    let attribute = match (has_time, micros.rem_euclid(DAY_MICROS) == 0) {
        (Some(true), _) | (_, false) => date_instant_attribute(definition),
        (Some(false), true) => date_day_attribute(definition),
        (None, true) => return Ok(None),
    };
    Ok(Some(IntegerFact {
        attribute,
        value: micros,
    }))
}

/// A Date property value that is not an RFC 3339 date-time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDate;

/// Says a document's date sort facts of `definition` were derived from its
/// rows of it by a build that writes them: a property row fact
/// ([`row_attribute`]) whose value names no record. A projection writes it
/// beside each Date or empty row's own row fact, so a build without the date
/// facts, which replaces or removes a definition's row facts when its value
/// changes, removes it too.
pub fn date_facts_marker(definition: Uuid) -> ExactFact {
    ExactFact {
        attribute: row_attribute(definition),
        value: ExactValue::utf8(DATE_FACTS_DERIVED).expect("marker is bounded"),
    }
}

/// Says every date sort fact of a document was derived by a build that
/// writes them: the [`date_facts_marker`] of the nil definition, which no
/// property has. A projection writes it with a complete property snapshot,
/// which a build without the date facts replaces whole, removing it.
pub fn document_date_facts_marker() -> ExactFact {
    date_facts_marker(Uuid::nil())
}

/// The documents whose `definition` date sort facts may be missing or
/// stale: those without [`document_date_facts_marker`], and those with a
/// row of `definition` but no [`date_facts_marker`] of it (a build without
/// the facts changed its value, or its value does not say whether it has a
/// time). A query ordered by those facts is answered locally only when this
/// predicate, joined to each of its partition predicates, matches nothing.
pub fn date_sort_fence(definition: Uuid) -> PredicateExpr {
    let marked = |fact: ExactFact| PredicateExpr::Exact {
        attribute: fact.attribute,
        value: fact.value,
    };
    PredicateExpr::Or(
        Box::new(PredicateExpr::Not(Box::new(marked(
            document_date_facts_marker(),
        )))),
        Box::new(PredicateExpr::And(
            Box::new(PredicateExpr::ExactExists {
                attribute: row_attribute(definition),
            }),
            Box::new(PredicateExpr::Not(Box::new(marked(date_facts_marker(
                definition,
            ))))),
        )),
    )
}

/// Due date: one of the date definitions whose sorts read the sort index.
pub const DUE_DATE: Uuid = Uuid::from_u128(0x0000_0001_0000_0000_0000_0000_0000_0004);
/// Start date: the other date definition whose sorts read the sort index.
pub const START_DATE: Uuid = Uuid::from_u128(0x0000_0001_0000_0000_0000_0000_0000_0015);
/// Status: one of the option definitions whose sorts read the sort index.
pub const STATUS: Uuid = Uuid::from_u128(0x0000_0001_0000_0000_0000_0000_0000_0002);
/// Priority: the other option definition whose sorts read the sort index.
pub const PRIORITY: Uuid = Uuid::from_u128(0x0000_0001_0000_0000_0000_0000_0000_0003);

/// The task date definitions the sort index holds (the system due and start
/// dates). Sorts by any other date definition compute their key per match.
pub const INDEXED_DATE_DEFINITIONS: [Uuid; 2] = [DUE_DATE, START_DATE];
/// The task option definitions the sort index holds (system status and
/// priority).
pub const INDEXED_OPTION_DEFINITIONS: [Uuid; 2] = [STATUS, PRIORITY];

/// Every sort index fact's attribute starts with this.
const SORT_INDEX_PREFIX: &str = "psort-";

/// The sort index fact of a task's `definition` date in `direction`: the
/// date at offset zero and the task's update time, packed as
/// [`predicate_index::SortKey::value`] packs them, a missing date included.
pub fn sort_index_date_attribute(definition: Uuid, direction: SortDirection) -> Token {
    let side = match direction {
        SortDirection::Asc => 'a',
        SortDirection::Desc => 'd',
    };
    Token::new(format!("{SORT_INDEX_PREFIX}{side}:{definition}"))
        .expect("UUID attribute is bounded")
}

/// The sort index fact a task with `option` of `definition` holds: its
/// update time packed as rank zero, so the option's tasks read in update
/// order.
pub fn sort_index_option_attribute(definition: Uuid, option: Uuid) -> Token {
    Token::new(format!("{SORT_INDEX_PREFIX}o:{definition}:{option}"))
        .expect("UUID attribute is bounded")
}

/// Exact fact on a task the sort index of a definition (the value: its 16
/// bytes) may misplace. For a date: its date facts may be stale, so the index
/// holds none for it (its document lacks [`document_date_facts_marker`], or
/// has a row of the definition without [`date_facts_marker`]). For an option
/// definition: it has no update time, so the walk of tasks without a ranked
/// option, which reads update times, would miss it. Sorts on the definition
/// read the index only while no document has it.
pub fn sort_index_unproven_attribute() -> Token {
    Token::new(format!("{SORT_INDEX_PREFIX}u")).expect("attribute is bounded")
}

/// [`sort_index_unproven_attribute`] for `definition`.
pub fn sort_index_unproven(definition: Uuid) -> ExactFact {
    ExactFact {
        attribute: sort_index_unproven_attribute(),
        value: ExactValue::new(definition.as_bytes()).expect("UUID value is bounded"),
    }
}

fn unproven_pair(definition: Uuid) -> (Token, ExactValue) {
    let fact = sort_index_unproven(definition);
    (fact.attribute, fact.value)
}

/// Whether an attribute is a sort index fact.
pub fn is_sort_index_attribute(attribute: &Token) -> bool {
    attribute.as_str().starts_with(SORT_INDEX_PREFIX)
}

/// The documents the sort index covers: tasks of the current Soup profile.
pub fn sort_index_scope() -> SortKeyIndexScope {
    SortKeyIndexScope {
        partition: vocabulary::document_partition(),
        required: (
            vocabulary::document_sub_type(),
            ExactValue::utf8("task").expect("sub-type is bounded"),
        ),
    }
}

/// The sort index a date sort of `definition` reads, `None` for a
/// definition it does not hold.
pub fn date_sort_index(definition: Uuid, direction: SortDirection) -> Option<SortKeyIndex> {
    INDEXED_DATE_DEFINITIONS
        .contains(&definition)
        .then(|| SortKeyIndex {
            scope: sort_index_scope(),
            unproven: unproven_pair(definition),
            walk: SortKeyWalk::Date {
                attribute: sort_index_date_attribute(definition, direction),
            },
        })
}

/// The sort index an option sort of `definition` reads, for these options,
/// `None` for a definition it does not hold.
pub fn option_sort_index(definition: Uuid, options: &[Uuid]) -> Option<SortKeyIndex> {
    INDEXED_OPTION_DEFINITIONS
        .contains(&definition)
        .then(|| SortKeyIndex {
            scope: sort_index_scope(),
            unproven: unproven_pair(definition),
            walk: SortKeyWalk::Options {
                options: options
                    .iter()
                    .map(|option| SortKeyOption {
                        value: ExactValue::new(option.as_bytes()).expect("UUID value is bounded"),
                        attribute: sort_index_option_attribute(definition, *option),
                    })
                    .collect(),
            },
        })
}

fn is_indexed_task(document: &IndexDocument) -> bool {
    let scope = sort_index_scope();
    document.profile == vocabulary::profile_v6()
        && document.partition == scope.partition
        && document
            .exact_facts
            .iter()
            .any(|fact| fact.attribute == scope.required.0 && fact.value == scope.required.1)
}

/// The sort index facts a document's other facts give: none for a document
/// outside [`sort_index_scope`].
fn sort_index_facts(document: &IndexDocument) -> (Vec<IntegerFact>, Vec<ExactFact>) {
    let mut sorts = Vec::new();
    let mut exact = Vec::new();
    if !is_indexed_task(document) {
        return (sorts, exact);
    }
    let sort_fact = |attribute: &Token| {
        document
            .sort_facts
            .iter()
            .find(|fact| &fact.attribute == attribute)
            .map(|fact| fact.value)
    };
    let has_exact = |fact: &ExactFact| document.exact_facts.contains(fact);
    let updated = sort_fact(&vocabulary::updated_at());
    let current = has_exact(&document_date_facts_marker());
    for definition in INDEXED_DATE_DEFINITIONS {
        let row = row_attribute(definition);
        let has_row = document
            .exact_facts
            .iter()
            .any(|fact| fact.attribute == row && fact.value != date_facts_marker(definition).value);
        if !current || (has_row && !has_exact(&date_facts_marker(definition))) {
            exact.push(sort_index_unproven(definition));
            continue;
        }
        // As `SortKey::primary` reads it at offset zero: a timed value before
        // a whole day.
        let primary = sort_fact(&date_instant_attribute(definition))
            .or_else(|| sort_fact(&date_day_attribute(definition)))
            .map(|micros| micros.div_euclid(60_000_000));
        for direction in [SortDirection::Asc, SortDirection::Desc] {
            sorts.push(IntegerFact {
                attribute: sort_index_date_attribute(definition, direction),
                value: pack_sort_key(primary, direction, updated),
            });
        }
    }
    for definition in INDEXED_OPTION_DEFINITIONS {
        if updated.is_none() {
            exact.push(sort_index_unproven(definition));
        }
        let select = select_attribute(definition);
        for fact in document
            .exact_facts
            .iter()
            .filter(|fact| fact.attribute == select)
        {
            let Ok(option) = Uuid::from_slice(fact.value.as_bytes()) else {
                continue;
            };
            sorts.push(IntegerFact {
                attribute: sort_index_option_attribute(definition, option),
                value: pack_sort_key(Some(0), SortDirection::Asc, updated),
            });
        }
    }
    (sorts, exact)
}

/// Replace a document's sort index facts with the ones its other facts
/// give, returning whether that changed it. Every composed document passes
/// through here (`cache_core`'s `derive_sort_facts`), so a projection, an
/// optimistic patch and the backfill all write the same facts.
pub fn derive_sort_index(document: &mut IndexDocument) -> bool {
    let (sorts, exact) = sort_index_facts(document);
    let held_sorts = document
        .sort_facts
        .iter()
        .filter(|fact| is_sort_index_attribute(&fact.attribute))
        .cloned()
        .collect::<Vec<_>>();
    let held_exact = document
        .exact_facts
        .iter()
        .filter(|fact| is_sort_index_attribute(&fact.attribute))
        .cloned()
        .collect::<Vec<_>>();
    let mut wanted_sorts = sorts.clone();
    wanted_sorts.sort();
    let mut wanted_exact = exact.clone();
    wanted_exact.sort();
    let mut sorted_held_sorts = held_sorts;
    sorted_held_sorts.sort();
    let mut sorted_held_exact = held_exact;
    sorted_held_exact.sort();
    if sorted_held_sorts == wanted_sorts && sorted_held_exact == wanted_exact {
        return false;
    }
    document
        .sort_facts
        .retain(|fact| !is_sort_index_attribute(&fact.attribute));
    document
        .exact_facts
        .retain(|fact| !is_sort_index_attribute(&fact.attribute));
    document.sort_facts.extend(sorts);
    document.exact_facts.extend(exact);
    document.canonicalize();
    true
}

/// A shadow's sort index facts are as uncertain as the facts they come from:
/// its update time, date facts and markers, and options. A query that reads
/// them depends on those sources too (`SortKey::attributes`), so this keeps
/// the stored uncertainty truthful rather than deciding membership.
pub fn sort_index_uncertainty(document: &IndexDocument, uncertainty: &mut OptimisticUncertainty) {
    let mut derived = vec![sort_index_unproven_attribute()];
    let mut sources = vec![
        vocabulary::updated_at(),
        vocabulary::document_sub_type(),
        document_date_facts_marker().attribute,
    ];
    for definition in INDEXED_DATE_DEFINITIONS {
        derived.push(sort_index_date_attribute(definition, SortDirection::Asc));
        derived.push(sort_index_date_attribute(definition, SortDirection::Desc));
        sources.extend([
            row_attribute(definition),
            date_instant_attribute(definition),
            date_day_attribute(definition),
        ]);
    }
    for definition in INDEXED_OPTION_DEFINITIONS {
        sources.push(select_attribute(definition));
        let select = select_attribute(definition);
        derived.extend(
            document
                .exact_facts
                .iter()
                .filter(|fact| fact.attribute == select)
                .filter_map(|fact| Uuid::from_slice(fact.value.as_bytes()).ok())
                .map(|option| sort_index_option_attribute(definition, option)),
        );
    }
    if sources
        .iter()
        .any(|attribute| uncertainty.affects(attribute))
    {
        uncertainty.mark(&derived);
    } else {
        uncertainty.clear(derived);
    }
}

/// Whether a sort fact belongs to this property projection family.
pub fn is_property_sort_attribute(attribute: &Token) -> bool {
    ["property-date-at:", "property-date-day:"]
        .iter()
        .any(|prefix| attribute.as_str().starts_with(prefix))
}

/// Whether an attribute belongs to this property projection family.
pub fn is_property_attribute(attribute: &Token) -> bool {
    ["property-select:", "property-entity:", "property-row:"]
        .iter()
        .any(|prefix| attribute.as_str().starts_with(prefix))
}

/// A cached-Mail profile containing the same canonical message facts plus properties.
pub fn mail_profile() -> Profile {
    Profile::new(mail::token(MAIL_PROFILE))
}
/// Token of [`mail_profile`].
pub const MAIL_PROFILE: &str = "soup-mail-v6";

fn supported(ast: &EntityFilterAst) -> bool {
    supported_expr(ast.properties_filter.as_deref(), |literal| {
        // Current view selections are untyped. Typed property-row lookups need
        // association evidence not present in the GraphQL property snapshot.
        literal.entity_type.is_none()
            && matches!(
                &literal.value,
                PropertyMatchValue::SelectOption(_) | PropertyMatchValue::EntityRef(_)
            )
    })
}

fn property_predicate(
    ast: &EntityFilterAst,
    partition: &Token,
) -> Result<PredicateExpr, CompileError> {
    compile_expr(ast.properties_filter.as_deref(), |literal| {
        if partition == &vocabulary::channel_partition() {
            // Channels have no properties in Soup. Preserve Boolean semantics
            // for negations rather than pretending all property filters exclude them.
            return Ok(PredicateExpr::None);
        }
        Ok(match &literal.value {
            PropertyMatchValue::SelectOption(id) => {
                exact_uuid(select_attribute(literal.property_definition_id), id)
            }
            PropertyMatchValue::EntityRef(id) => exact_utf8(
                entity_attribute(literal.property_definition_id),
                id.to_string(),
            )?,
            PropertyMatchValue::DateRange(_) => {
                unreachable!("date property literals are ineligible for the local index");
            }
        })
    })
}

fn add_properties(
    ast: &EntityFilterAst,
    query: ValidatedIndexQuery,
    profile: Profile,
) -> Result<LocalCompileOutcome, CompileError> {
    let mut query = query.as_query().clone();
    query.profile = profile;
    if ast.favorites_only == Some(true) {
        for partition in &mut query.partitions {
            partition.predicate = PredicateExpr::And(
                Box::new(std::mem::replace(
                    &mut partition.predicate,
                    PredicateExpr::None,
                )),
                Box::new(mail::boolean("is-favorited", true)),
            );
        }
    }
    if ast.properties_filter.is_some() {
        for partition in &mut query.partitions {
            partition.predicate = PredicateExpr::And(
                Box::new(std::mem::replace(
                    &mut partition.predicate,
                    PredicateExpr::None,
                )),
                Box::new(property_predicate(ast, &partition.partition)?),
            );
        }
    }
    Ok(LocalCompileOutcome::Supported(ValidatedIndexQuery::new(
        query,
    )?))
}

/// Compile the current flat Soup profile without broadening any non-property filters.
/// Only this profile indexes agent sessions; the older ones refuse them.
pub fn compile_soup(
    ast: &EntityFilterAst,
    request: SoupFlatRequest,
) -> Result<LocalCompileOutcome, CompileError> {
    if let Some(outcome) = crm::compile(ast, request)? {
        return Ok(outcome);
    }
    if agent_sessions::present(ast) {
        return agent_sessions::compile(ast, request);
    }
    if !supported(ast) {
        return Ok(LocalCompileOutcome::Unsupported(
            UnsupportedReason::GlobalProperties,
        ));
    }
    let mut base = ast.clone();
    base.properties_filter = None;
    base.favorites_only = None;
    match compile_soup_flat_v4(&base, request)? {
        LocalCompileOutcome::Supported(query) => {
            add_properties(ast, query, vocabulary::profile_v6())
        }
        unsupported => Ok(unsupported),
    }
}

/// Compile current Mail properties while retaining readable-account and shared-grant gates.
pub fn compile_mail(
    ast: &EntityFilterAst,
    request: SoupFlatRequest,
    view: &str,
    links: &[Uuid],
    viewer: &str,
) -> Result<LocalCompileOutcome, CompileError> {
    if !supported(ast) {
        return Ok(LocalCompileOutcome::Unsupported(
            UnsupportedReason::GlobalProperties,
        ));
    }
    let mut base = ast.clone();
    base.properties_filter = None;
    base.favorites_only = None;
    match mail::compile(&base, request, view, links, viewer)? {
        LocalCompileOutcome::Supported(query) => add_properties(ast, query, mail_profile()),
        unsupported => Ok(unsupported),
    }
}
