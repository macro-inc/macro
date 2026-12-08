//! Sort facts derived from a document's other facts (`SortFactDerivation`).
//! A projection writes them as it projects; a cache written before a rule
//! existed gets them here, in place, from the facts it already holds, so its
//! records and queued mutations stay.

use super::*;
use crate::sql::Sql;
use item_filter_index::SORT_FACT_DERIVATIONS;
use predicate_index::SortFactDerivation;

const VERSION_KEY: &str = "sort_fact_derivations";
/// The Mail attachment facts (`mail_attachments`), listed beside the rules
/// though they are not a sort: this entry once every document has them, the
/// same followed by `@` and the next batch while their backfill runs, and
/// none before it starts. Every storage-13 build rewrites this key with its
/// own list when it opens a cache that lists anything else, so a build
/// without the facts, which may then write Mail documents without them,
/// drops the entry, and this build backfills from the start again.
const MAIL_ATTACHMENT_FACTS: &str = "mail-attachment-facts:1";
const META_SELECT: &str = "SELECT value FROM meta WHERE key = ?1";
const META_UPSERT: &str = "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value";

/// The tables of one layer of index documents.
pub(super) struct Tables {
    pub(super) documents: &'static str,
    pub(super) exact: &'static str,
    pub(super) integers: &'static str,
    pub(super) sorts: &'static str,
    pub(super) optimistic: bool,
}

pub(super) const AUTHORITATIVE: Tables = Tables {
    documents: "index_documents",
    exact: "exact_facts",
    integers: "integer_facts",
    sorts: "sort_facts",
    optimistic: false,
};

pub(super) const OPTIMISTIC: Tables = Tables {
    documents: "optimistic_index_documents",
    exact: "optimistic_exact_facts",
    integers: "optimistic_integer_facts",
    sorts: "optimistic_sort_facts",
    optimistic: true,
};

/// The property date facts (`property_dates`), listed after the attachment
/// facts the same way: this entry once every document has them, followed by
/// `@` and the next batch while their backfill runs, none before it starts.
const PROPERTY_DATE_FACTS: &str = "property-date-facts:2";

/// Where each backfill this list records stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Backfills {
    /// The Mail attachment facts' next batch, `None` once written.
    pub(super) attachments: Option<mail_attachments::Position>,
    /// The property date facts' next batch, `None` once written.
    pub(super) dates: Option<property_dates::Position>,
}

impl Backfills {
    /// A cache that holds no document: none lacks a fact.
    const WRITTEN: Self = Self {
        attachments: None,
        dates: None,
    };
}

/// A backfill's entry: its name once written, none before it starts, and
/// its name, `@` and its position while it runs.
fn entry(name: &str, position: Option<String>) -> Option<String> {
    match position {
        None => Some(name.to_owned()),
        Some(position) if position.is_empty() => None,
        Some(position) => Some(format!("{name}@{position}")),
    }
}

/// The list this build writes: its rules, then where each backfill stands.
fn fingerprint(derivations: &[SortFactDerivation], backfills: Backfills) -> String {
    let attachments = entry(
        MAIL_ATTACHMENT_FACTS,
        backfills
            .attachments
            .map(mail_attachments::Position::encode),
    );
    let dates = entry(
        PROPERTY_DATE_FACTS,
        backfills.dates.map(property_dates::Position::encode),
    );
    derivations
        .iter()
        .map(SortFactDerivation::fingerprint)
        .chain(attachments)
        .chain(dates)
        .collect::<Vec<_>>()
        .join(";")
}

/// The backfills a list this build wrote records, or `None` for a list it
/// did not write: its rules then an entry per backfill, in that order.
fn parse(applied: &str) -> Option<Backfills> {
    let mut entries = applied
        .split(';')
        .filter(|entry| !entry.is_empty())
        .peekable();
    for derivation in SORT_FACT_DERIVATIONS {
        if entries.next()? != derivation.fingerprint() {
            return None;
        }
    }
    // A backfill's entry: `None` once written, else where it stands (empty
    // before it starts).
    let mut backfill = |name: &str| -> Option<String> {
        let Some(entry) = entries.peek() else {
            return Some(String::new());
        };
        if *entry == name {
            entries.next();
            return None;
        }
        match entry
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('@'))
        {
            Some(position) => {
                let position = position.to_owned();
                entries.next();
                Some(position)
            }
            None => Some(String::new()),
        }
    };
    let attachments = match backfill(MAIL_ATTACHMENT_FACTS) {
        None => None,
        Some(position) if position.is_empty() => Some(mail_attachments::Position::Queue),
        Some(position) => Some(mail_attachments::Position::decode(&position)?),
    };
    let dates = match backfill(PROPERTY_DATE_FACTS) {
        None => None,
        Some(position) if position.is_empty() => Some(property_dates::Position::START),
        Some(position) => Some(property_dates::Position::decode(&position)?),
    };
    entries
        .next()
        .is_none()
        .then_some(Backfills { attachments, dates })
}

fn saved(connection: &Db) -> Result<String, TursoStorageError> {
    let versions = driver::query(connection, META_SELECT, vec![text(VERSION_KEY)])?;
    Ok(match versions.as_slice() {
        [row] => required_text(row, 0)?,
        _ => String::new(),
    })
}

fn save(connection: &Db, backfills: Backfills) -> Result<(), TursoStorageError> {
    driver::execute(
        connection,
        META_UPSERT,
        vec![
            text(VERSION_KEY),
            text(&fingerprint(SORT_FACT_DERIVATIONS, backfills)),
        ],
    )?;
    Ok(())
}

/// The backfills the saved list records, as this build reads them.
fn current(connection: &Db) -> Result<Backfills, TursoStorageError> {
    parse(&saved(connection)?).ok_or_else(invariant)
}

/// Records a new cache: it holds no document, so none lacks a fact.
pub(super) fn save_version(connection: &Db) -> Result<(), TursoStorageError> {
    save(connection, Backfills::WRITTEN)
}

/// Records where the attachment facts stand, `None` once they are written.
pub(super) fn save_attachment_position(
    connection: &Db,
    position: Option<mail_attachments::Position>,
) -> Result<(), TursoStorageError> {
    let backfills = current(connection)?;
    save(
        connection,
        Backfills {
            attachments: position,
            ..backfills
        },
    )
}

/// Records where the property date facts stand, `None` once they are written.
pub(super) fn save_date_position(
    connection: &Db,
    position: Option<property_dates::Position>,
) -> Result<(), TursoStorageError> {
    let backfills = current(connection)?;
    save(
        connection,
        Backfills {
            dates: position,
            ..backfills
        },
    )
}

/// Applies each current rule the cache was not last written with to every
/// stored document once, and returns where each backfill stands: `None`
/// once every document has its facts, else the batch it writes next
/// ([`mail_attachments::step`], [`property_dates::step`], run after the
/// open). A rule already applied is left alone, so adding one does not
/// rewrite what the others derived. A list this build did not write keeps a
/// backfill's entry only when it says its facts are written; it then starts
/// over. A build without a backfill's facts drops its entry this way, and
/// may since have written documents without them.
pub(super) fn ensure_version(connection: &Db) -> Result<Backfills, TursoStorageError> {
    let applied = saved(connection)?;
    if let Some(backfills) = parse(&applied) {
        return Ok(backfills);
    }
    let applied = applied.split(';').collect::<BTreeSet<_>>();
    let backfills = Backfills {
        attachments: (!applied.contains(MAIL_ATTACHMENT_FACTS))
            .then_some(mail_attachments::Position::Queue),
        dates: (!applied.contains(PROPERTY_DATE_FACTS)).then_some(property_dates::Position::START),
    };
    driver::write_transaction(connection, driver::Durability::Cache, || {
        for derivation in SORT_FACT_DERIVATIONS {
            if !applied.contains(derivation.fingerprint().as_str()) {
                derive(connection, derivation)?;
            }
        }
        save(connection, backfills)
    })?;
    Ok(backfills)
}

/// `?start, ?start+1, ...` for `count` parameters.
pub(super) fn placeholders(start: usize, count: usize) -> Sql {
    Sql::numbered_placeholders(start, count)
}

/// `first` followed by every profile the derivation applies to.
fn with_profiles(first: Vec<Value>, derivation: &SortFactDerivation) -> Vec<Value> {
    first
        .into_iter()
        .chain(derivation.profiles.iter().map(|profile| text(profile)))
        .collect()
}

fn derive(connection: &Db, derivation: &SortFactDerivation) -> Result<(), TursoStorageError> {
    let profiles = derivation.profiles.len();
    // Statements that bind the target alone take the profiles from ?2, those
    // that bind the target and the source from ?3.
    let after_target = placeholders(2, profiles);
    let after_source = placeholders(3, profiles);
    for tables in [AUTHORITATIVE, OPTIMISTIC] {
        let Tables {
            documents,
            exact,
            sorts,
            ..
        } = tables;
        driver::execute(
            connection,
            &crate::sql!(
                "DELETE FROM {sorts} WHERE attribute = ?1 AND document_id IN (SELECT id FROM {documents} WHERE profile IN ({after_target}))",
                sorts,
                documents,
                after_target
            ),
            with_profiles(vec![text(derivation.target)], derivation),
        )?;
        let mut parameters = with_profiles(
            vec![text(derivation.target), text(derivation.source)],
            derivation,
        );
        let mut required = Sql::new();
        for (attribute, value) in derivation.required {
            let attribute_parameter = parameters.len() + 1;
            parameters.push(text(attribute));
            parameters.push(Value::from_blob(value.to_vec()));
            let value_parameter = attribute_parameter + 1;
            required.push(crate::sql!(" AND EXISTS (SELECT 1 FROM {exact} AS e WHERE e.document_id = s.document_id AND e.attribute = {attribute_parameter} AND e.value = {value_parameter})", exact, attribute_parameter = Sql::placeholder(attribute_parameter), value_parameter = Sql::placeholder(value_parameter)));
        }
        let eligible = crate::sql!(
            "FROM {sorts} AS s JOIN {documents} AS d ON d.id = s.document_id WHERE s.attribute = ?2 AND d.profile IN ({after_source}){required}",
            sorts,
            documents,
            after_source,
            required
        );
        driver::execute(
            connection,
            &crate::sql!(
                "INSERT INTO {sorts} (document_id, attribute, value) SELECT s.document_id, ?1, s.value {eligible}",
                sorts,
                eligible
            ),
            parameters,
        )?;
        mark_over_limit_incomplete(connection, &tables, sorts, derivation.target, None)?;
    }
    derive_uncertainty(connection, derivation)
}

/// Gives each uncertain optimistic row the uncertainty composition gives a
/// derived fact: as uncertain as its source and required facts. Rows store
/// either a list of uncertain attributes or "all except" a certain list, so
/// each is decoded and rewritten with the shared rule rather than in SQL.
fn derive_uncertainty(
    connection: &Db,
    derivation: &SortFactDerivation,
) -> Result<(), TursoStorageError> {
    let rows = driver::query(
        connection,
        &crate::sql!(
            "SELECT u.document_id, d.profile, u.attribute FROM optimistic_uncertain_attributes AS u JOIN optimistic_index_documents AS d ON d.id = u.document_id WHERE d.profile IN ({profiles}) ORDER BY u.document_id",
            profiles = placeholders(1, derivation.profiles.len())
        ),
        with_profiles(Vec::new(), derivation),
    )?;
    let mut documents: Vec<(i64, String, Vec<String>)> = Vec::new();
    for row in &rows {
        let document_id = required_i64(row, 0)?;
        let attribute = required_text(row, 2)?;
        match documents.last_mut() {
            Some((last, _, attributes)) if *last == document_id => attributes.push(attribute),
            _ => documents.push((document_id, required_text(row, 1)?, vec![attribute])),
        }
    }
    for (document_id, profile, attributes) in documents {
        let stored = parse_optimistic_uncertainty(attributes)?;
        let profile = Profile::new(Token::new(&profile).map_err(|_| invariant())?);
        let mut derived = stored.clone();
        derivation.apply_uncertainty(&profile, &mut derived);
        if derived == stored {
            continue;
        }
        driver::execute(
            connection,
            "DELETE FROM optimistic_uncertain_attributes WHERE document_id = ?1",
            vec![Value::from_i64(document_id)],
        )?;
        write_optimistic_uncertainty(connection, document_id, derived)?;
    }
    Ok(())
}

/// A document an added `attribute` of the `facts` table took past
/// `MAX_ATTRIBUTES_PER_DOCUMENT` distinct attributes becomes incomplete, as
/// composition makes it, so its queries fall back and loads do not refuse it:
/// an authority `Missing`, which keeps retained server rows, a shadow `Dirty`.
/// Each table's distinct attributes, summed, bound the document's from above,
/// so SQL selects the few documents holding the fact with that many and Rust
/// counts the attributes the three tables share once. With `among`, only
/// those documents are checked, each by its key: the attribute's rows, which
/// the other form reads, grow with every batch that writes them.
pub(super) fn mark_over_limit_incomplete(
    connection: &Db,
    tables: &Tables,
    facts: &'static str,
    attribute: &str,
    among: Option<&[i64]>,
) -> Result<(), TursoStorageError> {
    let Tables {
        documents,
        exact,
        integers,
        sorts,
        optimistic,
    } = tables;
    let limit = predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT;
    let over_limit = |id: &'static str| {
        crate::sql!(
            "(SELECT COUNT(DISTINCT c.attribute) FROM {exact} AS c WHERE c.document_id = {id}) + (SELECT COUNT(DISTINCT c.attribute) FROM {integers} AS c WHERE c.document_id = {id}) + (SELECT COUNT(DISTINCT c.attribute) FROM {sorts} AS c WHERE c.document_id = {id}) > {limit}",
            exact = *exact,
            integers = *integers,
            sorts = *sorts,
            id,
            limit = Sql::constant::<{ predicate_index::MAX_ATTRIBUTES_PER_DOCUMENT as i64 }>()
        )
    };
    let (sql, parameters) = match among {
        Some([]) => return Ok(()),
        Some(among) => (
            crate::sql!(
                "SELECT d.id FROM {documents} AS d WHERE d.id IN ({ids}) AND EXISTS (SELECT 1 FROM {facts} AS s WHERE s.document_id = d.id AND s.attribute = {attribute_parameter}) AND {over_limit}",
                documents = *documents,
                ids = placeholders(1, among.len()),
                facts,
                attribute_parameter = Sql::placeholder(among.len() + 1),
                over_limit = over_limit("d.id")
            ),
            among
                .iter()
                .copied()
                .map(Value::from_i64)
                .chain([text(attribute)])
                .collect(),
        ),
        None => (
            crate::sql!(
                "SELECT DISTINCT s.document_id FROM {facts} AS s WHERE s.attribute = ?1 AND {over_limit}",
                facts,
                over_limit = over_limit("s.document_id")
            ),
            vec![text(attribute)],
        ),
    };
    let candidates = driver::query(connection, &sql, parameters)?;
    for row in candidates {
        let document_id = required_i64(&row, 0)?;
        let mut attributes = BTreeSet::new();
        for table in [exact, integers, sorts] {
            for row in driver::query(
                connection,
                &crate::sql!(
                    "SELECT DISTINCT attribute FROM {table} WHERE document_id = ?1",
                    table = *table
                ),
                vec![Value::from_i64(document_id)],
            )? {
                attributes.insert(required_text(&row, 0)?);
            }
        }
        if attributes.len() <= limit {
            continue;
        }
        let missing = projection_state_code(ProjectionIncompleteKind::Missing);
        let dirty = projection_state_code(ProjectionIncompleteKind::Dirty);
        if *optimistic {
            driver::execute(
                connection,
                &crate::sql!(
                    "UPDATE {documents} SET state = ?2, incomplete_kind = ?3 WHERE id = ?1",
                    documents = *documents
                ),
                vec![
                    Value::from_i64(document_id),
                    Value::from_i64(OptimisticIndexDocumentState::Incomplete as i64),
                    Value::from_i64(dirty),
                ],
            )?;
        } else {
            driver::execute(
                connection,
                &crate::sql!(
                    "UPDATE {documents} SET state = ?2 WHERE id = ?1",
                    documents = *documents
                ),
                vec![Value::from_i64(document_id), Value::from_i64(missing)],
            )?;
        }
        for table in [exact, integers, sorts] {
            driver::execute(
                connection,
                &crate::sql!("DELETE FROM {table} WHERE document_id = ?1", table = *table),
                vec![Value::from_i64(document_id)],
            )?;
        }
    }
    Ok(())
}
