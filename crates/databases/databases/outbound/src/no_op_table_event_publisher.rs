/// A publisher for hosts with no gateway (AI tool processes, tests): the
/// write still commits, clients simply refresh on their own.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoOpTableEventPublisher;

impl TableEventPublisher for NoOpTableEventPublisher {
    type Error = std::convert::Infallible;

    async fn database_changed(&self, _database_id: DatabaseId) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn table_changed(
        &self,
        _database_id: DatabaseId,
        _table_id: TableId,
        _version: TableVersion,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn awareness(
        &self,
        _database_id: DatabaseId,
        _user_id: &MacroUserIdStr<'_>,
        _can_edit: bool,
        _state: &Awareness,
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}
