//! Typed ledger fidelity notes, rendered into the report's existing warning lines.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use import_notion_core::model::{NotionId, OptionMatch};
use serde::{Deserialize, Serialize};

mod notices;
mod views;
pub use notices::{ImportNotice, ImportNoticeKind};
pub use views::ViewWarning;

/// The computation whose value is retained as a fixed snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropertySnapshotKind {
    /// A Notion formula.
    Formula,
    /// A Notion rollup.
    Rollup,
}

/// Why an occurrence used a link or an approximate view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceLossReason {
    /// Its source was absent from the approved review.
    NotReviewed,
    /// The reviewed source was excluded or imported as tasks.
    NotImported,
    /// The connection cannot read its destination.
    NoAccess,
    /// Its destination is missing.
    NotFound,
    /// Its destination could not be resolved.
    Unresolved,
    /// No selected tab was supplied, so Notion's first tab was assumed.
    DefaultTabAssumed,
    /// Its selected tab was unavailable, so the Macro default view was used.
    DefaultView,
}

/// A source that cannot safely continue against its reserved destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStopReason {
    /// The destination refused this source's schema or request.
    DatabaseRejected,
    /// The recorded source destination is no longer available.
    DestinationMissing,
    /// This source's destination denies the owner access.
    DestinationNotPermitted,
    /// A source-scoped reservation failed three times in this generation.
    ReservationRetriesExhausted,
    /// Unexpected source-local failures exhausted their consecutive budget.
    UnexpectedReservationErrors,
    /// Repeated Notion read failures persisted for at least a day.
    NotionPersistentFailure,
    /// The interrupted run never approved this external dependency in its current review.
    DependencyNotApproved,
    /// A newer worker recorded prerequisites this reader cannot interpret.
    UnsupportedMarker,
    /// An ancestor acquired an explicit grant after reservation.
    PersonalFolderShared,
    /// An older interrupted writer did not record its column-planning facts.
    MissingSchemaPlan,
    /// Stable property ids or kinds no longer fit the reserved schema.
    SchemaChanged,
    /// A readable shared database has no durable holder table marker.
    HolderMarkerMissing,
    /// Its recorded table is no longer present in the readable database.
    RecordedTableMissing,
}
impl std::fmt::Display for SourceStopReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::DatabaseRejected => "the database rejected this source's schema or request; references retain their Notion links",
            Self::DestinationMissing => "this source's database destination was not found; references retain their Notion links",
            Self::DestinationNotPermitted => "this source's database destination does not permit access; references retain their Notion links",
            Self::ReservationRetriesExhausted => "this source's database reservation could not finish after 3 attempts; references retain their Notion links",
            Self::NotionPersistentFailure => "Notion kept failing for this database; it was imported as a link",
            Self::UnexpectedReservationErrors => "an unexpected error stopped this source after 3 consecutive attempts; references retain their Notion links",
            Self::DependencyNotApproved => "external dependency was not explicitly included in this review; re-plan to include it",
            Self::UnsupportedMarker => "this import contains unsupported written markers; resume with an upgraded importer before writing this source",
            Self::PersonalFolderShared => "folder sharing changed after reservation; no personal rows were added; re-import into an owner-only folder",
            Self::MissingSchemaPlan => "this interrupted database has no recorded schema-planning facts; re-import this source to reserve its columns safely",
            Self::SchemaChanged => "Notion source schema changed after schema planning; re-import this source to reserve compatible columns",
            Self::HolderMarkerMissing => "the source holder's recorded table marker is missing; references retain their Notion links",
            Self::RecordedTableMissing => "the recorded source table no longer exists in this database; references retain their Notion links",
        })
    }
}
impl std::error::Error for SourceStopReason {}

/// Private metadata accepts existing text notes and cumulative typed counts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum FidelityWarning {
    /// A source stopped without changing incompatible columns or exposing rows.
    SourceStopped {
        /// Source display title.
        title: String,
        /// Typed reason for stopping this source.
        reason: SourceStopReason,
    },
    /// Legacy prose decoded from older rows; new writers use typed variants.
    Text(String),
    /// Occurrence losses counted from durable, distinct occurrence facts.
    References {
        /// Why this reference lost fidelity.
        reason: ReferenceLossReason,
        /// Database display title.
        title: String,
        /// Cumulative distinct losses for this group.
        count: u32,
    },
    /// Select values omitted because the reserved schema has no matching option.
    OmittedOptions {
        /// Property display name.
        property: String,
        /// Option display label.
        option: String,
        /// Identity available when matching the reserved option.
        matched_by: OptionMatch,
        /// Cumulative distinct losses for this group.
        count: u32,
    },
    /// People assignments omitted because their account could not be matched.
    UnmappedPeople {
        /// Database display title.
        source: String,
        /// Property display title.
        property: String,
        /// Cumulative omitted assignments.
        count: u32,
    },
    /// A counted saved-view loss with translator-provided semantics.
    ViewLoss(ViewWarning),
    /// A formula or rollup imported as a fixed value.
    PropertySnapshot {
        /// Source identity, never printed.
        source_id: NotionId,
        /// Source property identity, never printed.
        property_id: String,
        /// Database display title.
        source: String,
        /// Property display title.
        property: String,
        /// Formula or rollup.
        kind: PropertySnapshotKind,
    },
    /// A source property without an importable Macro representation.
    PropertyOmitted {
        /// Source identity, never printed.
        source_id: NotionId,
        /// Source property identity, never printed.
        property_id: String,
        /// Database display title.
        source: String,
        /// Property display title.
        property: String,
        /// Source's unsupported property type, such as button.
        notion_type: String,
    },
    /// Future or malformed warning entries that this reader cannot display.
    UnsupportedEntries {
        /// Number of unsupported entries in this source's metadata.
        unsupported_entries: u32,
    },
    /// A typed source/body/planning notice.
    Notice {
        /// Semantic notice and object identity.
        notice: ImportNotice,
    },
}

#[cfg(any(test, feature = "test-utils"))]
impl From<String> for FidelityWarning {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}
#[cfg(any(test, feature = "test-utils"))]
impl From<&str> for FidelityWarning {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl FidelityWarning {
    /// Decode each stored entry independently, preserving readable warnings.
    pub fn decode_entries(value: &serde_json::Value) -> Vec<Self> {
        let Some(entries) = value.as_array() else {
            tracing::warn!(
                unsupported_entries = 1,
                "Unsupported import warning metadata"
            );
            return vec![Self::UnsupportedEntries {
                unsupported_entries: 1,
            }];
        };
        let mut warnings = Vec::with_capacity(entries.len());
        let mut unsupported_entries = 0u32;
        for entry in entries {
            match serde_json::from_value(entry.clone()) {
                Ok(warning) => warnings.push(warning),
                Err(_) => unsupported_entries = unsupported_entries.saturating_add(1),
            }
        }
        if unsupported_entries > 0 {
            tracing::warn!(unsupported_entries, "Unsupported import warning entries");
            warnings.push(Self::UnsupportedEntries {
                unsupported_entries,
            });
        }
        warnings
    }

    /// Merge cumulative snapshots within one source, taking maximum counts across retries.
    /// Reports call this separately for each source; counts never merge across sources.
    pub fn merge(warnings: impl IntoIterator<Item = Self>) -> Vec<Self> {
        let mut unsupported = 0;
        let mut text = BTreeSet::new();
        let mut stopped = BTreeSet::new();
        let mut references: BTreeMap<_, u32> = BTreeMap::new();
        let mut options: BTreeMap<_, u32> = BTreeMap::new();
        let mut people: BTreeMap<_, u32> = BTreeMap::new();
        let mut views: BTreeMap<_, u32> = BTreeMap::new();
        let mut structured = BTreeSet::new();
        for warning in warnings {
            match warning {
                Self::UnsupportedEntries {
                    unsupported_entries,
                } => {
                    unsupported = unsupported.max(unsupported_entries);
                }
                Self::ViewLoss(mut loss) => {
                    let count = loss.count;
                    loss.count = 0;
                    let known = views.entry(loss).or_default();
                    *known = (*known).max(count);
                }
                warning @ (Self::PropertySnapshot { .. }
                | Self::PropertyOmitted { .. }
                | Self::Notice { .. }) => {
                    structured.insert(warning);
                }
                Self::SourceStopped { title, reason } => {
                    stopped.insert((title, reason));
                }
                Self::Text(message) => {
                    text.insert(message);
                }
                Self::References {
                    reason,
                    title,
                    count,
                } => {
                    let known = references.entry((reason, title)).or_default();
                    *known = (*known).max(count);
                }
                Self::UnmappedPeople {
                    source,
                    property,
                    count,
                } => {
                    let known = people.entry((source, property)).or_default();
                    *known = (*known).max(count);
                }
                Self::OmittedOptions {
                    property,
                    option,
                    matched_by,
                    count,
                } => {
                    let known = options.entry((property, option, matched_by)).or_default();
                    *known = (*known).max(count);
                }
            }
        }
        stopped
            .into_iter()
            .map(|(title, reason)| Self::SourceStopped { title, reason })
            .chain(text.into_iter().map(Self::Text))
            .chain(
                references
                    .into_iter()
                    .map(|((reason, title), count)| Self::References {
                        reason,
                        title,
                        count,
                    }),
            )
            .chain(
                options
                    .into_iter()
                    .map(
                        |((property, option, matched_by), count)| Self::OmittedOptions {
                            property,
                            option,
                            matched_by,
                            count,
                        },
                    ),
            )
            .chain(
                people
                    .into_iter()
                    .map(|((source, property), count)| Self::UnmappedPeople {
                        source,
                        property,
                        count,
                    }),
            )
            .chain(views.into_iter().map(|(mut loss, count)| {
                loss.count = count;
                Self::ViewLoss(loss)
            }))
            .chain(structured)
            .chain((unsupported > 0).then_some(Self::UnsupportedEntries {
                unsupported_entries: unsupported,
            }))
            .collect()
    }

    /// A warning suitable for users, never a serialized enum or raw object id.
    pub fn render(&self) -> String {
        match self {
            Self::UnsupportedEntries {
                unsupported_entries,
            } => {
                let entries = if *unsupported_entries == 1 {
                    "entry"
                } else {
                    "entries"
                };
                format!(
                    "{unsupported_entries} unsupported warning {entries} could not be displayed; use an updated importer to read them."
                )
            }
            Self::ViewLoss(loss) => loss.render(),
            Self::PropertySnapshot {
                source,
                property,
                kind,
                ..
            } => {
                let computation = match kind {
                    PropertySnapshotKind::Formula => "formula",
                    PropertySnapshotKind::Rollup => "rollup",
                };
                format!(
                    "Database “{source}”: “{property}” is a fixed snapshot of the Notion {computation}, not a live {computation}."
                )
            }
            Self::PropertyOmitted {
                source,
                property,
                notion_type,
                ..
            } => format!(
                "Database “{source}”: property “{property}” was omitted because Notion {notion_type} properties are not supported."
            ),
            Self::Notice { notice } => notice.render(),
            Self::SourceStopped {
                title,
                reason: SourceStopReason::NotionPersistentFailure,
            } => format!("Notion kept failing for {title}, so it was imported as a link."),
            Self::SourceStopped {
                title,
                reason: SourceStopReason::UnexpectedReservationErrors,
            } => format!(
                "An unexpected error stopped {title} after 3 consecutive attempts; it was imported as a link."
            ),
            Self::SourceStopped { title, reason } => format!("Database {title} stopped: {reason}."),
            Self::Text(message) => message.clone(),
            Self::References {
                reason,
                title,
                count,
            } => {
                let (noun, verb, links) = if *count == 1 {
                    ("reference", "was", "a named Notion link")
                } else {
                    ("references", "were", "named Notion links")
                };
                let explanation = match reason {
                    ReferenceLossReason::NotReviewed => {
                        format!("{verb} not reviewed; kept as {links}")
                    }
                    ReferenceLossReason::NotImported => {
                        format!("{verb} not imported as a database; kept as {links}")
                    }
                    ReferenceLossReason::NoAccess => {
                        format!("could not be read; kept as {links}")
                    }
                    ReferenceLossReason::NotFound => {
                        format!("{verb} not found; kept as {links}")
                    }
                    ReferenceLossReason::Unresolved => {
                        format!("could not be resolved; kept as {links}")
                    }
                    ReferenceLossReason::DefaultTabAssumed => {
                        "had no selected tab; default tab assumed".into()
                    }
                    ReferenceLossReason::DefaultView => {
                        "used the default view because the selected tab was unavailable".into()
                    }
                };
                format!("{count} {noun} to database \"{title}\" {explanation}.")
            }
            Self::UnmappedPeople {
                source,
                property,
                count,
            } => {
                let (noun, verb) = if *count == 1 {
                    ("person assignment", "was")
                } else {
                    ("people assignments", "were")
                };
                format!(
                    "{count} {noun} in database “{source}”, property “{property}”, could not be matched to Macro users and {verb} omitted."
                )
            }
            Self::OmittedOptions {
                property,
                option,
                matched_by,
                count,
            } => {
                let (noun, verb) = if *count == 1 {
                    ("value", "was")
                } else {
                    ("values", "were")
                };
                format!(
                    "{count} {noun} of option \"{option}\" in \"{property}\" {verb} omitted: no reserved option matched by {matched_by}. Rows containing only unmatched options show an empty cell, so views filtering on this column may hide them."
                )
            }
        }
    }
}

/// An occurrence or value loss persisted atomically with its row/body marker.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceLossFact {
    /// Original page/row identity, used only for deduplication and resume.
    pub object: NotionId,
    /// Typed loss and human-facing context, without a body snapshot.
    pub detail: SourceLossDetail,
}

/// The small facts needed to reconstruct a report after an interrupted flush.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SourceLossDetail {
    /// One database occurrence, identified independently of its display title.
    Reference {
        /// Source container identity, if readable.
        container: Option<NotionId>,
        /// Occurrence ordinal, or byte offset for a tag without identity.
        ordinal: usize,
        /// Database display title.
        title: String,
        /// Why this reference lost fidelity.
        reason: ReferenceLossReason,
    },
    /// A row option omitted by the reserved column plan.
    Option {
        /// Stable source property identity.
        property_id: String,
        /// Property display name.
        property: String,
        /// Stable source option identity, if supplied.
        option_id: Option<String>,
        /// Option display label.
        option: String,
        /// Identity available when matching the reserved option.
        matched_by: OptionMatch,
    },
    /// Unmapped assignments on one completed row, without person names or ids.
    UnmappedPeople {
        /// Database display title.
        source: String,
        /// Stable source property identity.
        property_id: String,
        /// Property display title.
        property: String,
        /// Number of omitted assignments on this row.
        count: u32,
    },
    /// A typed body-resolution notice persisted with its completed body.
    Notice {
        /// Structured note with stable identity.
        notice: ImportNotice,
    },
    /// A legacy body-resolution sentence retained for older ledger rows.
    Text {
        /// Human-readable detail retained across resume.
        message: String,
    },
}

impl SourceLossFact {
    /// Keep display text out of the ledger key's btree tuple budget. Source
    /// identities and occurrence ordinals remain exact for deduplication.
    pub fn bound_display_text(&mut self) {
        fn bound_bytes(text: &mut String, max_bytes: usize) {
            let mut output = String::new();
            let mut truncated = false;
            for character in text.chars() {
                let character = if character.is_control() {
                    ' '
                } else {
                    character
                };
                if output.len() + character.len_utf8() > max_bytes - '…'.len_utf8() {
                    truncated = true;
                    break;
                }
                output.push(character);
            }
            if truncated {
                output.push('…');
            }
            *text = output;
        }
        let bounded = |text: &mut String| bound_bytes(text, 512);
        match &mut self.detail {
            SourceLossDetail::Reference { title, .. } => bounded(title),
            SourceLossDetail::Option {
                property, option, ..
            } => {
                bounded(property);
                bounded(option);
            }
            SourceLossDetail::UnmappedPeople {
                source, property, ..
            } => {
                bounded(source);
                bounded(property);
            }
            SourceLossDetail::Notice { notice } => {
                // Three display strings share the key's byte budget for a tab choice.
                let limit = if matches!(notice.kind, ImportNoticeKind::TabChosen { .. }) {
                    256
                } else {
                    512
                };
                notice.bound_text(|text| bound_bytes(text, limit));
            }
            SourceLossDetail::Text { message } => bounded(message),
        }
    }

    /// Count unique facts from completed rows together with this phase's new facts.
    pub fn warnings(facts: impl IntoIterator<Item = Self>) -> Vec<FidelityWarning> {
        let mut text = BTreeSet::new();
        let mut notices = BTreeSet::new();
        let mut references: BTreeMap<_, u32> = BTreeMap::new();
        let mut options: BTreeMap<_, u32> = BTreeMap::new();
        let mut people: BTreeMap<_, u32> = BTreeMap::new();
        for fact in facts.into_iter().collect::<HashSet<_>>() {
            match fact.detail {
                SourceLossDetail::Reference { title, reason, .. } => {
                    let count = references.entry((reason, title)).or_default();
                    *count = count.saturating_add(1);
                }
                SourceLossDetail::Option {
                    property,
                    option,
                    matched_by,
                    ..
                } => {
                    let count = options.entry((property, option, matched_by)).or_default();
                    *count = count.saturating_add(1);
                }
                SourceLossDetail::UnmappedPeople {
                    source,
                    property,
                    count,
                    ..
                } => {
                    let known = people.entry((source, property, fact.object)).or_default();
                    *known = (*known).max(count);
                }
                SourceLossDetail::Notice { notice } => {
                    notices.insert(notice);
                }
                SourceLossDetail::Text { message } => {
                    text.insert(message);
                }
            }
        }
        let mut totals: BTreeMap<_, u32> = BTreeMap::new();
        for ((source, property, _), count) in people {
            let total = totals.entry((source, property)).or_default();
            *total = (*total).saturating_add(count);
        }
        text.into_iter()
            .map(FidelityWarning::Text)
            .chain(references.into_iter().map(|((reason, title), count)| {
                FidelityWarning::References {
                    reason,
                    title,
                    count,
                }
            }))
            .chain(
                options
                    .into_iter()
                    .map(|((property, option, matched_by), count)| {
                        FidelityWarning::OmittedOptions {
                            property,
                            option,
                            matched_by,
                            count,
                        }
                    }),
            )
            .chain(totals.into_iter().map(|((source, property), count)| {
                FidelityWarning::UnmappedPeople {
                    source,
                    property,
                    count,
                }
            }))
            .chain(
                notices
                    .into_iter()
                    .map(|notice| FidelityWarning::Notice { notice }),
            )
            .collect()
    }
}

#[cfg(test)]
mod warning_decode_tests {
    use super::*;
    use import_notion_core::views::{ViewLossKind, ViewSetting, ViewType};

    #[test]
    fn new_fidelity_variants_round_trip_without_untagged_collisions() {
        let id = NotionId::parse("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap();
        let warnings = [
            FidelityWarning::Text("Legacy warning".into()),
            FidelityWarning::SourceStopped {
                title: "Work".into(),
                reason: SourceStopReason::SchemaChanged,
            },
            FidelityWarning::References {
                reason: ReferenceLossReason::NotImported,
                title: "Work".into(),
                count: 2,
            },
            FidelityWarning::OmittedOptions {
                property: "Status".into(),
                option: "New".into(),
                matched_by: OptionMatch::Id,
                count: 2,
            },
            FidelityWarning::UnmappedPeople {
                source: "Work".into(),
                property: "Owner".into(),
                count: 2,
            },
            FidelityWarning::UnsupportedEntries {
                unsupported_entries: 2,
            },
            FidelityWarning::ViewLoss(ViewWarning {
                source_id: id.clone(),
                view_id: id.clone(),
                source: "Work".into(),
                view: "Board".into(),
                kind: ViewLossKind::Setting,
                setting: ViewSetting::ColumnVisibility,
                layout: ViewType::Table,
                properties: vec!["Owner".into()],
                count: 2,
            }),
            FidelityWarning::PropertySnapshot {
                source_id: id.clone(),
                property_id: "formula".into(),
                source: "Work".into(),
                property: "Total".into(),
                kind: PropertySnapshotKind::Formula,
            },
            FidelityWarning::PropertySnapshot {
                source_id: id.clone(),
                property_id: "rollup".into(),
                source: "Work".into(),
                property: "Sum".into(),
                kind: PropertySnapshotKind::Rollup,
            },
            FidelityWarning::PropertyOmitted {
                source_id: id.clone(),
                property_id: "button".into(),
                source: "Work".into(),
                property: "Run".into(),
                notion_type: "button".into(),
            },
            FidelityWarning::Notice {
                notice: ImportNotice::new(&id, "Work", ImportNoticeKind::SchemaMetadataDrift),
            },
        ];
        for original in warnings {
            let stored = serde_json::to_value(&original).unwrap();
            let decoded: FidelityWarning = serde_json::from_value(stored.clone()).unwrap();
            assert_eq!(decoded, original);
            if let serde_json::Value::Object(mut future) = stored {
                future.insert("future_kind".into(), serde_json::json!(true));
                assert_eq!(
                    FidelityWarning::decode_entries(&serde_json::json!([future])),
                    vec![FidelityWarning::UnsupportedEntries {
                        unsupported_entries: 1,
                    }],
                    "a future superset must not silently decode as {original:?}"
                );
            }
        }
    }
}

#[cfg(test)]
mod test;
