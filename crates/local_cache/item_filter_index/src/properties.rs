//! Select-option and entity-reference filters shared by Soup and Mail.
//! Property snapshots are versioned independently of the immutable server capsules.

use super::*;
use predicate_index::{ExactFact, IntegerFact};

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
