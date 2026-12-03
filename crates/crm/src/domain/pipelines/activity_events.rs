//! Pipeline-specific projection into the durable activity vocabulary.

/// A pipeline rename captured under its write lock.
#[cfg(feature = "outbound")]
pub(crate) struct PipelineRenamed {
    /// Stable identity of the renamed pipeline.
    pub(crate) id: String,
    /// Previous and committed display names.
    pub(crate) change: activity::domain::models::NameChange,
}

#[cfg(feature = "outbound")]
impl activity::DomainActivity for PipelineRenamed {
    const ENTITY_TYPE: activity::EntityType = activity::EntityType::CrmPipeline;

    fn entity_id(&self) -> &str {
        &self.id
    }

    fn into_action(self) -> activity::Action {
        activity::Action::Renamed(self.change)
    }
}
