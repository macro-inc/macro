use macro_user_id::user_id::MacroUserIdStr;
use sqlx::types::Uuid;
use std::{collections::HashMap, time::Duration};
use {
    channels_core::channel_names::ChannelNameMatch,
    channels_core::channel_names::ChannelNameSearch, channels_core::channel_names::ChannelNames,
    channels_core::channel_names::ChannelNamesFuture,
};

/// A channel names port that fails an unexpected lookup or simulates a slow,
/// unreachable database when the test requires an in-flight search.
pub(super) struct UnreachableChannelNames(pub Option<Duration>);

impl UnreachableChannelNames {
    async fn read<T>(&self) -> Result<T, sqlx::Error> {
        let timeout = self.0.expect("unexpected channel name lookup");
        tokio::time::sleep(timeout).await;
        Err(sqlx::Error::PoolTimedOut)
    }
}

impl ChannelNames for UnreachableChannelNames {
    type Err = sqlx::Error;

    fn batch_resolve_channel_names<'a>(
        &'a self,
        _: &'a [Uuid],
        _: MacroUserIdStr<'a>,
    ) -> ChannelNamesFuture<'a, HashMap<Uuid, String>, Self::Err> {
        Box::pin(self.read())
    }

    fn resolve_channel_name_for_viewers<'a>(
        &'a self,
        _: Uuid,
        _: &'a [MacroUserIdStr<'a>],
    ) -> ChannelNamesFuture<'a, HashMap<MacroUserIdStr<'static>, String>, Self::Err> {
        Box::pin(self.read())
    }

    fn match_channel_names<'a>(
        &'a self,
        _: ChannelNameSearch<'a>,
    ) -> ChannelNamesFuture<'a, Vec<ChannelNameMatch>, Self::Err> {
        Box::pin(self.read())
    }
}
