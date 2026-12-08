//! Soup `PROPERTY` sorts a host answers from cached facts: a date property
//! (due or start date) or an option property (status, priority). The server
//! orders them by `key ASC|DESC NULLS LAST, updated_at DESC, id DESC`
//! (`soup_outbound` `page_order`); the query compiles to a
//! [`predicate_index::SortKey`] that orders the same way.

use cache_core::predicate::{
    PredicateIndexStorage,
    reconciliation::{PredicateBaselineEntry, PredicateReconciliation},
};
use item_filter_index::{properties as facts, vocabulary};
use predicate_index::{
    ExactValue, PredicateExpr, RecordKey, SortDirection, SortKey, SortKeyPrimary, SortRank,
    ValidatedIndexQuery,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::{SoupFilterCacheAdapterError, SoupFilterCompileOutcome};

fn error(error: impl std::fmt::Display) -> SoupFilterCacheAdapterError {
    SoupFilterCacheAdapterError(error.to_string())
}

/// The property a `PROPERTY` sort orders by, as the client knows it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum PropertySort {
    /// A date property. A date without a time sorts at midnight in a zone
    /// `offset_minutes` east of UTC: the viewer's offset now.
    #[serde(rename_all = "camelCase")]
    Date {
        /// Property definition.
        definition_id: Uuid,
        /// The viewer's UTC offset, in minutes east.
        offset_minutes: i32,
    },
    /// A select-option property: the lowest rank among the chosen options,
    /// which is the server's lowest `display_order`.
    #[serde(rename_all = "camelCase")]
    Option {
        /// Property definition.
        definition_id: Uuid,
        /// Each option's rank. An option without one sorts as no value.
        ranks: Vec<OptionRank>,
    },
}

/// One option's rank in an option sort.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptionRank {
    /// Select option.
    pub option_id: Uuid,
    /// Its display order.
    pub rank: i64,
}

impl PropertySort {
    /// The date definition of a sort that reads the sort index
    /// (`facts::INDEXED_DATE_DEFINITIONS`). A host skips the per-request
    /// date fence for it while storage reports every task's index facts
    /// current, and runs the fence otherwise, as for any date sort.
    pub fn indexed_date_definition(&self) -> Option<Uuid> {
        match self {
            Self::Date { definition_id, .. }
                if facts::INDEXED_DATE_DEFINITIONS.contains(definition_id) =>
            {
                Some(*definition_id)
            }
            _ => None,
        }
    }

    fn sort_key(&self, direction: SortDirection) -> Result<SortKey, SoupFilterCacheAdapterError> {
        let primary = match self {
            Self::Date {
                definition_id,
                offset_minutes,
            } => SortKeyPrimary::Date {
                instant: facts::date_instant_attribute(*definition_id),
                whole_day: facts::date_day_attribute(*definition_id),
                whole_day_offset_minutes: *offset_minutes,
            },
            Self::Option {
                definition_id,
                ranks,
            } => SortKeyPrimary::Rank {
                attribute: facts::select_attribute(*definition_id),
                // The option facts hold each id's 16 bytes (`properties::prepare`).
                ranks: ranks
                    .iter()
                    .map(|rank| {
                        Ok(SortRank {
                            value: ExactValue::new(rank.option_id.as_bytes().to_vec())
                                .map_err(error)?,
                            rank: rank.rank,
                        })
                    })
                    .collect::<Result<_, SoupFilterCacheAdapterError>>()?,
            },
        };
        let index = match self {
            Self::Date { definition_id, .. } => facts::date_sort_index(*definition_id, direction),
            Self::Option {
                definition_id,
                ranks,
            } => facts::option_sort_index(
                *definition_id,
                &ranks.iter().map(|rank| rank.option_id).collect::<Vec<_>>(),
            ),
        };
        Ok(SortKey {
            primary,
            direction,
            secondary: vocabulary::updated_at(),
            index,
        })
    }
}

fn direction(sort_direction: &str) -> Result<SortDirection, SoupFilterCacheAdapterError> {
    match sort_direction {
        "ASC" => Ok(SortDirection::Asc),
        "DESC" => Ok(SortDirection::Desc),
        _ => Err(error("invalid entity-filter sort direction")),
    }
}

/// Compile a first-page Soup request sorted by `sort` against the current
/// property profile. It is answered from the server while `storage` is still
/// writing the facts it reads into documents stored before they existed.
pub fn compile_current_property_sort_request<S: PredicateIndexStorage>(
    storage: &S,
    filters: serde_json::Value,
    sort_direction: &str,
    limit: u16,
    sort: &PropertySort,
) -> Result<SoupFilterCompileOutcome, SoupFilterCacheAdapterError> {
    let direction = direction(sort_direction)?;
    // The filter compiles as an update-time sort does; only the order differs.
    let SoupFilterCompileOutcome::Supported(query) =
        crate::compile_current_filter_request(filters, "UPDATED_AT", sort_direction, limit)?
    else {
        return Ok(SoupFilterCompileOutcome::Unsupported);
    };
    let mut query = query.as_query().clone();
    query.sort_attribute = vocabulary::updated_at();
    query.sort_direction = SortDirection::Asc;
    query.tie_break_direction = SortDirection::Desc;
    query.sort_key = Some(sort.sort_key(direction)?);
    let query = ValidatedIndexQuery::new(query).map_err(error)?;
    if crate::awaits_backfill(storage, &query) {
        return Ok(SoupFilterCompileOutcome::Unsupported);
    }
    Ok(SoupFilterCompileOutcome::Supported(query))
}

/// For a date sort, the query a host reconciles, with no baseline, before
/// answering `query` locally: the complete documents `query` matches whose
/// date facts may be missing or stale ([`facts::date_sort_fence`]). The host
/// orders the page only when it finds none
/// ([`property_sort_fence_clear`]); otherwise the server orders it. A
/// document whose projection is not complete is not read for its facts:
/// reconciliation places it by the server page's evidence or leaves it out.
/// An option sort reads facts every build writes and has no fence.
pub fn property_sort_fence_query(
    query: &ValidatedIndexQuery,
    sort: &PropertySort,
) -> Result<Option<ValidatedIndexQuery>, SoupFilterCacheAdapterError> {
    let PropertySort::Date { definition_id, .. } = sort else {
        return Ok(None);
    };
    let fence = facts::date_sort_fence(*definition_id);
    let mut fenced = query.as_query().clone();
    for partition in &mut fenced.partitions {
        let predicate = std::mem::replace(&mut partition.predicate, PredicateExpr::All);
        partition.predicate = PredicateExpr::And(Box::new(predicate), Box::new(fence.clone()));
    }
    fenced.sort_key = None;
    fenced.sort_direction = SortDirection::Desc;
    fenced.limit = 1;
    ValidatedIndexQuery::new(fenced).map(Some).map_err(error)
}

/// Whether reconciling a fence query found no document the local order
/// could misplace.
pub fn property_sort_fence_clear(fenced: &PredicateReconciliation) -> bool {
    fenced.keys.is_empty()
}

/// Server-page evidence for a property-sorted page: the row's key (minutes
/// for a date, as [`SortKey`] computes it with the request's offset; the rank
/// for an option) and its update time.
pub fn property_sort_baseline_entry(
    record_key: String,
    primary: Option<i64>,
    updated_at: &str,
    sort_direction: &str,
) -> Result<PredicateBaselineEntry, SoupFilterCacheAdapterError> {
    let direction = direction(sort_direction)?;
    let record_key = RecordKey::new(record_key).map_err(error)?;
    let updated_at = chrono::DateTime::parse_from_rfc3339(updated_at).map_err(error)?;
    Ok(PredicateBaselineEntry {
        record_key,
        sort_value: predicate_index::pack_sort_key(
            primary,
            direction,
            Some(predicate_index::utc_timestamp_micros(updated_at.to_utc())),
        ),
    })
}
