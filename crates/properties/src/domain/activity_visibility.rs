//! Current property and embedded-reference authorization for historical activity.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::sync::Arc;
use tracing::Instrument;

use activity::{
    Action, ActivityPayloadFuture, ActivityPayloadVisibility, ActivityRecord, RecordedAction,
};
use entity_access::domain::models::{
    AccessError, Entity, EntityAccessReceipt, EntityPermission, EntityType,
};
use entity_access::domain::ports::EntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use models_properties::EntityReference;
use models_properties::service::property_value::PropertyValue;
use serde_json::Value;
use uuid::Uuid;

use super::service::{PropertiesService, TeamReceipt};

/// Filters activity with the owning properties service and primary-backed entity access.
/// Pass an access service backed by the primary database, not a replica.
pub struct PropertiesActivityPayloadVisibility<P, A> {
    properties: Arc<P>,
    access: Arc<A>,
}

impl<P, A> PropertiesActivityPayloadVisibility<P, A> {
    /// Compose current definition and entity authorization for activity reads.
    pub fn new(properties: Arc<P>, access: Arc<A>) -> Self {
        Self { properties, access }
    }
}

/// Decode through the canonical property codec so unrecognized or malformed
/// JSON cannot disguise a reference. Accepted values are reserialized.
pub(crate) fn decode_value(raw: &Value) -> Option<(Value, Vec<EntityReference>)> {
    let value: PropertyValue = serde_json::from_value(raw.clone()).ok()?;
    let references = match &value {
        PropertyValue::EntityRef(references) => {
            let mut entities = Vec::new();
            for reference in references {
                // User values identify assignees, including bots. They are not
                // protected entities, and normal property reads expose them.
                if reference.entity_type == models_properties::EntityType::User {
                    if MacroUserIdStr::parse_from_str(&reference.entity_id).is_err()
                        && bot_id::BotIdStr::parse_from_str(&reference.entity_id).is_err()
                    {
                        return None;
                    }
                } else {
                    entities.push(reference.clone());
                }
            }
            entities
        }
        _ => Vec::new(),
    };
    Some((serde_json::to_value(value).ok()?, references))
}

pub(crate) fn prepare(
    mut record: ActivityRecord,
) -> Option<(ActivityRecord, Vec<Uuid>, Vec<EntityReference>)> {
    let mut ids = Vec::new();
    let mut references = Vec::new();
    match &mut record.action {
        RecordedAction::Unknown { .. } => return None,
        RecordedAction::Known(Action::CallLinked(link)) => {
            Uuid::parse_str(&link.call_id).ok()?;
            references.push(EntityReference::new(
                link.call_id.clone(),
                models_properties::EntityType::CallRecord,
            ));
        }
        RecordedAction::Known(Action::PropertyChanged(change)) => {
            ids.push(Uuid::parse_str(&change.property).ok()?);
            for raw in [&mut change.from, &mut change.to].into_iter().flatten() {
                let (value, refs) = decode_value(raw)?;
                *raw = value;
                references.extend(refs);
            }
        }
        RecordedAction::Known(Action::RecordMerged(merge)) => {
            for dropped in &mut merge.dropped {
                ids.push(Uuid::parse_str(&dropped.property).ok()?);
                let (value, refs) = decode_value(&dropped.value)?;
                dropped.value = value;
                references.extend(refs);
            }
        }
        RecordedAction::Known(_) => {}
    }
    Some((record, ids, references))
}

fn denied(error: &AccessError) -> bool {
    matches!(
        error,
        AccessError::Unauthorized
            | AccessError::UnauthorizedWithMessage(_)
            | AccessError::NotFound(_)
            | AccessError::BadRequest(_)
    )
}

impl<P: PropertiesService, A: EntityAccessService> ActivityPayloadVisibility
    for PropertiesActivityPayloadVisibility<P, A>
{
    fn filter_payloads(
        &self,
        viewer: Option<MacroUserIdStr<'static>>,
        records: Vec<ActivityRecord>,
    ) -> ActivityPayloadFuture<'_> {
        let span = tracing::info_span!(
            "activity.authorize_payloads",
            record_count = i64::try_from(records.len()).unwrap_or(i64::MAX),
            retained_count = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        Box::pin(
            async move {
                let result: Result<Vec<ActivityRecord>, Box<dyn Error + Send + Sync>> =
                    async move {
                        let prepared: Vec<_> = records.into_iter().filter_map(prepare).collect();
                        let Some(viewer) = viewer else {
                            return Ok(prepared
                                .into_iter()
                                .filter_map(|(record, ids, references)| {
                                    (ids.is_empty() && references.is_empty()).then_some(record)
                                })
                                .collect());
                        };

                        let ids: HashSet<_> = prepared
                            .iter()
                            .flat_map(|(_, ids, _)| ids.iter().copied())
                            .collect();
                        let team: Option<TeamReceipt> = if ids.is_empty() {
                            None
                        } else {
                            self.access
                                .get_user_team(&viewer)
                                .await?
                                .map(|team| {
                                    EntityAccessReceipt::try_new_authenticated_user(
                                        viewer.clone(),
                                        Entity {
                                            entity_id: team.team_id.to_string(),
                                            entity_type: EntityType::Team,
                                        },
                                        EntityPermission::TeamRole { role: team.role },
                                    )
                                })
                                .transpose()?
                        };
                        let mut readable = HashSet::new();
                        let ids: Vec<_> = ids.into_iter().collect();
                        for chunk in ids.chunks(256) {
                            readable.extend(
                                self.properties
                                    .get_readable_property_definitions_batch(
                                        chunk,
                                        &viewer,
                                        team.as_ref(),
                                    )
                                    .await?,
                            );
                        }

                        let prepared: Vec<_> = prepared
                            .into_iter()
                            .filter(|(_, ids, _)| ids.iter().all(|id| readable.contains(id)))
                            .collect();
                        let references: HashSet<_> = prepared
                            .iter()
                            .flat_map(|(_, _, references)| references)
                            .map(|reference| {
                                (
                                    super::model::canonical_entity_type(reference.entity_type),
                                    reference.entity_id.clone(),
                                )
                            })
                            .collect();
                        let references: Vec<_> = references
                            .into_iter()
                            .map(|(kind, id)| kind.with_entity_string(id))
                            .collect();
                        let mut checked = HashMap::new();
                        for chunk in references.chunks(256) {
                            // Reuse document/thread batching and the access service's
                            // bounded concurrency for kinds with individual checks.
                            let permissions = self
                                .access
                                .get_entity_permissions(&viewer, None, chunk)
                                .await;
                            if permissions.len() != chunk.len() {
                                return Err(std::io::Error::other(
                                    "incomplete activity permissions",
                                )
                                .into());
                            }
                            for (reference, permission) in chunk.iter().zip(permissions) {
                                let visible = match permission {
                                    Ok(_) => true,
                                    Err(error) if denied(&error) => false,
                                    Err(error) => {
                                        return Err(Box::new(error) as Box<dyn Error + Send + Sync>);
                                    }
                                };
                                checked.insert(
                                    (reference.entity_type, reference.entity_id.as_ref()),
                                    visible,
                                );
                            }
                        }
                        let retained = prepared
                            .into_iter()
                            .filter_map(|(record, _, references)| {
                                references
                                    .iter()
                                    .all(|reference| {
                                        checked.get(&(
                                            super::model::canonical_entity_type(
                                                reference.entity_type,
                                            ),
                                            reference.entity_id.as_str(),
                                        )) == Some(&true)
                                    })
                                    .then_some(record)
                            })
                            .collect();
                        Ok(retained)
                    }
                    .await;
                let span = tracing::Span::current();
                match &result {
                    Ok(records) => {
                        span.record(
                            "retained_count",
                            i64::try_from(records.len()).unwrap_or(i64::MAX),
                        );
                        span.record("outcome", "ok");
                    }
                    Err(_) => {
                        span.record("outcome", "error");
                    }
                }
                result
            }
            .instrument(span),
        )
    }
}
