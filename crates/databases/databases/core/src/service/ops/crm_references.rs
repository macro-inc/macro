//! A cell may not newly reference a CRM company or person the writer can't
//! see: another member's private record, or a person under one. Entity
//! properties refuse the same references; cells write through the database
//! instead. What a cell already referenced, and what an undo puts back, stay
//! as they were.

use properties_types::EntityType;

use super::*;

/// Why an op is refused, as worded for a link to a database the viewer
/// can't reach.
const HIDDEN_RECORD: &str = "a referenced company or person is not accessible";

type References = HashSet<(EntityType, Uuid)>;

/// The CRM companies and people a value references.
fn crm_references(value: &PropertyValue) -> impl Iterator<Item = (EntityType, Uuid)> + '_ {
    let references = match value {
        PropertyValue::EntityRef(references) => references.as_slice(),
        _ => &[],
    };
    references
        .iter()
        .filter(|reference| {
            matches!(
                reference.entity_type,
                EntityType::Company | EntityType::Contact
            )
        })
        .filter_map(|reference| {
            Some((
                reference.entity_type,
                Uuid::parse_str(&reference.entity_id).ok()?,
            ))
        })
}

fn split(references: &References) -> (Vec<Uuid>, Vec<Uuid>) {
    let (mut companies, mut contacts) = (Vec::new(), Vec::new());
    for (kind, id) in references {
        match kind {
            EntityType::Company => companies.push(*id),
            EntityType::Contact => contacts.push(*id),
            _ => {}
        }
    }
    companies.sort_unstable();
    contacts.sort_unstable();
    (companies, contacts)
}

impl<Repository, Definitions, Cells, Events, Access, Broker>
    DatabasesServiceImpl<Repository, Definitions, Cells, Events, Access, Broker>
where
    Repository: DatabasesRepo,
    Definitions: ColumnDefinitionStore,
    Cells: CellStore,
    Events: TableEventPublisher,
    Access: AccessDirectory,
    Broker: MacroEventBroker,
{
    /// Refuses the first op whose cells newly reference a CRM record the
    /// viewer can't see. `writes` holds one write per op, in order.
    pub(super) async fn refuse_hidden_crm_references(
        &self,
        viewer: &Viewer,
        writes: &[Write],
    ) -> Result<(), DatabaseError> {
        let mut added: Vec<(usize, References)> = Vec::new();
        for (op, write) in writes.iter().enumerate() {
            let references = self.added_crm_references(write).await?;
            if !references.is_empty() {
                added.push((op, references));
            }
        }
        if added.is_empty() {
            return Ok(());
        }
        let all: References = added.iter().flat_map(|(_, refs)| refs).copied().collect();
        if !self.hides_any(viewer, &all).await? {
            return Ok(());
        }
        for (op, references) in &added {
            if self.hides_any(viewer, references).await? {
                return Err(refuse(*op, None, None, HIDDEN_RECORD));
            }
        }
        Ok(())
    }

    /// The CRM references a write adds: every one in rows it inserts, and
    /// those a cell it sets did not hold already.
    async fn added_crm_references(&self, write: &Write) -> Result<References, DatabaseError> {
        let mut added = References::new();
        match write {
            Write::InsertRows { rows, .. } => {
                for (_, value) in rows.iter().flatten() {
                    added.extend(crm_references(value));
                }
            }
            Write::UpdateRows { rows, .. } => {
                let mut set: HashMap<PropertyDefinitionId, Vec<(RowId, References)>> =
                    HashMap::new();
                for (row, cells) in rows {
                    for (definition, value) in cells {
                        let references: References =
                            value.iter().flat_map(crm_references).collect();
                        if !references.is_empty() {
                            set.entry(*definition).or_default().push((*row, references));
                        }
                    }
                }
                for (definition, cells) in set {
                    let rows: Vec<RowId> = cells.iter().map(|(row, _)| *row).collect();
                    let held = self
                        .cells
                        .column_cells(&rows, definition)
                        .await
                        .map_err(repository_error)?;
                    for (row, references) in cells {
                        let kept: References = held
                            .get(&row)
                            .into_iter()
                            .flat_map(crm_references)
                            .collect();
                        added.extend(references.difference(&kept));
                    }
                }
            }
            _ => {}
        }
        Ok(added)
    }

    async fn hides_any(
        &self,
        viewer: &Viewer,
        references: &References,
    ) -> Result<bool, DatabaseError> {
        let (companies, contacts) = split(references);
        self.definitions
            .hides_crm_records(viewer, &companies, &contacts)
            .await
            .map_err(repository_error)
    }
}
