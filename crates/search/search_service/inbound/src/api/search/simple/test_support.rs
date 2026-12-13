use channels_core::channel_names::ChannelNamePattern;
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

/// Records the name searches it is asked for and matches nothing.
#[derive(Default)]
pub(in crate::api::search) struct RecordingChannelNames(
    pub(in crate::api::search) std::sync::Mutex<Vec<Vec<ChannelNamePattern>>>,
);

impl ChannelNames for RecordingChannelNames {
    type Err = sqlx::Error;

    fn batch_resolve_channel_names<'a>(
        &'a self,
        _: &'a [sqlx::types::Uuid],
        _: macro_user_id::user_id::MacroUserIdStr<'a>,
    ) -> ChannelNamesFuture<'a, std::collections::HashMap<sqlx::types::Uuid, String>, Self::Err>
    {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }

    fn resolve_channel_name_for_viewers<'a>(
        &'a self,
        _: sqlx::types::Uuid,
        _: &'a [macro_user_id::user_id::MacroUserIdStr<'a>],
    ) -> ChannelNamesFuture<
        'a,
        std::collections::HashMap<macro_user_id::user_id::MacroUserIdStr<'static>, String>,
        Self::Err,
    > {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }

    fn match_channel_names<'a>(
        &'a self,
        search: ChannelNameSearch<'a>,
    ) -> ChannelNamesFuture<'a, Vec<ChannelNameMatch>, Self::Err> {
        self.0.lock().unwrap().push(search.patterns.to_vec());
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// A thread summary reader the tests never reach.
pub(in crate::api::search) struct NoSummaries;

impl email_thread_summary_core::ThreadSummaryReader for NoSummaries {
    type Err = email_thread_summary_core::ThreadSummaryError;

    fn thread_summaries<'a>(
        &'a self,
        _link_ids: &'a [Uuid],
        _thread_ids: &'a [Uuid],
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<
                        std::collections::HashMap<
                            Uuid,
                            email_types::service::message::ThreadHistoryInfo,
                        >,
                        Self::Err,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }
}
