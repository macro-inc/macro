//! The database operations a workflow sends, built from names and labels.

use std::collections::HashSet;

use databases_core::models::Viewer;
use databases_types::views::SortKey;
use databases_types::{
    CellWrite, ColumnChange, ColumnId, DatabaseOp, NewColumn, NewOption, OptionId, ViewChange,
};

use super::{
    FieldInput, FieldKind, NewField, PipelineField, PipelineOverview, PipelineViewSort,
    WorkflowError, fields,
};

/// The stage field every tracked pipeline starts with.
pub(super) const STAGE_FIELD: &str = "Stage";

/// The cells `set` writes, by field name.
pub(super) fn cells(
    overview: &PipelineOverview,
    set: &[(String, FieldInput)],
    viewer: &Viewer,
) -> Result<Vec<CellWrite>, WorkflowError> {
    let mut seen = HashSet::new();
    set.iter()
        .map(|(name, input)| {
            let field = overview.field(name)?;
            if !seen.insert(field.id) {
                return Err(WorkflowError::Invalid(format!(
                    "\"{}\" is set twice.",
                    field.name
                )));
            }
            Ok(CellWrite {
                column: field.id,
                value: fields::cell_value(field, input, &viewer.user_id)
                    .map_err(WorkflowError::Invalid)?,
            })
        })
        .collect()
}

pub(super) fn select_field<'a>(
    overview: &'a PipelineOverview,
    name: &str,
) -> Result<&'a PipelineField, WorkflowError> {
    let field = overview.field(name)?;
    if matches!(field.kind, FieldKind::Select | FieldKind::Tags) {
        Ok(field)
    } else {
        Err(WorkflowError::Invalid(format!(
            "\"{}\" has no options; only select fields such as Stage do.",
            field.name
        )))
    }
}

pub(super) fn add_options(
    overview: &PipelineOverview,
    field: &PipelineField,
    labels: &[String],
) -> DatabaseOp {
    DatabaseOp::Column {
        table: overview.pipeline.pipeline.table_id,
        column: field.id,
        change: ColumnChange::AddOptions {
            options: labels
                .iter()
                .map(|label| NewOption {
                    id: OptionId::generate(),
                    label: label.trim().to_owned(),
                })
                .collect(),
        },
    }
}

pub(super) fn add_field(
    overview: &PipelineOverview,
    field: &NewField,
) -> Result<DatabaseOp, WorkflowError> {
    if !field.options.is_empty() && !field.kind.takes_options() {
        return Err(WorkflowError::Invalid(format!(
            "\"{}\" is not a select field, so it takes no options.",
            field.name
        )));
    }
    Ok(DatabaseOp::Column {
        table: overview.pipeline.pipeline.table_id,
        column: ColumnId::generate(),
        change: ColumnChange::Create {
            definition: NewColumn::New {
                name: field.name.trim().to_owned(),
                kind: field.kind.column_kind(),
                options: field
                    .options
                    .iter()
                    .map(|label| NewOption {
                        id: OptionId::generate(),
                        label: label.trim().to_owned(),
                    })
                    .collect(),
                infer_type: false,
            },
            after: None,
        },
    })
}

/// The column `field` is when a pipeline is made with it, in the same
/// transaction (an imported pipeline). Only single-value fields: a cell
/// holding several values is set through [`add_field`] afterwards.
pub(super) fn provisioned_field(
    field: &NewField,
) -> Result<databases_core::provisioning::ProvisionedColumn, WorkflowError> {
    if !field.options.is_empty() && !field.kind.takes_options() {
        return Err(WorkflowError::Invalid(format!(
            "\"{}\" is not a select field, so it takes no options.",
            field.name
        )));
    }
    let kind = databases_core::catalog::PropertyType::from_column_kind(field.kind.column_kind());
    if kind.is_multi_select || kind.relation {
        return Err(WorkflowError::Invalid(format!(
            "\"{}\" holds several values; a pipeline is made with single-value fields only.",
            field.name
        )));
    }
    Ok(databases_core::provisioning::ProvisionedColumn {
        id: databases_core::models::ColumnId::generate(),
        name: field.name.trim().to_owned(),
        data_type: kind.data_type,
        entity_type: kind.specific_entity_type,
        options: field
            .options
            .iter()
            .map(|label| {
                (
                    macro_uuid::generate_uuid_v7(),
                    properties_types::service::property_option::PropertyOptionValue::String(
                        label.trim().to_owned(),
                    ),
                )
            })
            .collect(),
        nullable: true,
        protections: vec![],
    })
}

/// Preserve the saved query's filter while replacing only its sort keys.
pub(super) fn sort_view(
    overview: &PipelineOverview,
    change: &PipelineViewSort,
    removed_fields: &HashSet<ColumnId>,
) -> Result<DatabaseOp, WorkflowError> {
    let id = change.view_id.ok_or_else(|| WorkflowError::Invalid(
        "All records is a personal setting in the browser and cannot be changed here. Choose a saved pipeline view, or create a named view in the app first. Nothing was changed.".into(),
    ))?;
    let view = overview.views.iter().find(|view| view.id == id.into()).ok_or_else(|| {
        WorkflowError::Invalid("This pipeline has no saved view with that id. List its saved views and choose one; nothing was changed.".into())
    })?;
    let mut seen = HashSet::new();
    let mut sort = Vec::with_capacity(change.sort.len());
    for (name, direction) in &change.sort {
        let field = overview.field(name)?;
        if removed_fields.contains(&field.id) {
            return Err(WorkflowError::Invalid(format!(
                "Cannot sort by \"{}\" because that field is being deleted in the same edit.",
                field.name
            )));
        }
        if !seen.insert(field.id) {
            return Err(WorkflowError::Invalid(format!(
                "\"{}\" is sorted twice.",
                field.name
            )));
        }
        sort.push(SortKey {
            column: field.id,
            direction: *direction,
        });
    }
    let mut query = view.query.clone();
    query.sort = sort;
    Ok(DatabaseOp::View {
        table: overview.pipeline.pipeline.table_id,
        view: view.id,
        change: ViewChange::Update {
            name: None,
            query: Some(query),
            layout: None,
            display: None,
        },
    })
}
