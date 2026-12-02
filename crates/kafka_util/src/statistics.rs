//! Opt-in statistics delivery without changing assignment or commit behavior,
//! the logging of commits the broker refused, the partitions a member lost,
//! and the partitions it hasn't marked since they were assigned.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, PoisonError},
};

use opentelemetry::{KeyValue, metrics::Counter};
use rdkafka::{
    TopicPartitionList,
    client::{ClientContext, OAuthToken},
    config::RDKafkaLogLevel,
    consumer::{BaseConsumer, Consumer, ConsumerContext, Rebalance},
    error::{KafkaError, KafkaResult},
    statistics::Statistics,
    types::RDKafkaErrorCode,
};

/// A nonblocking observer of librdkafka statistics. Called while polling the
/// consumer; observers must not perform I/O or log entire statistics payloads.
pub type ConsumerStatistics = Arc<dyn Fn(&Statistics) + Send + Sync>;

/// Counter of partition positions librdkafka reset by `auto.offset.reset`
/// after an error, tagged `topic`. Usually the position was out of range and
/// the records between it and the new one were skipped; a truncated log or a
/// failing offset query also resets.
const OFFSET_RESETS: &str = "kafka.consumer.offset_resets";
/// librdkafka logs a reset after an error, and no other warning, under this
/// facility; it reports no error to the application.
const OFFSET_FACILITY: &str = "OFFSET";

pub(crate) struct StatisticsContext<C> {
    pub(crate) inner: C,
    pub(crate) observer: Option<ConsumerStatistics>,
    pub(crate) offset_resets: Counter<u64>,
    pub(crate) revoked: Revoked,
    pub(crate) unmarked: Unmarked,
}

/// The partitions a member lost since the application last asked, bounded by
/// the partitions the member can be assigned.
#[derive(Default)]
pub(crate) struct Revoked(Mutex<HashSet<(String, i32)>>);

impl Revoked {
    fn insert(&self, partitions: &TopicPartitionList) {
        let mut revoked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for partition in partitions.elements() {
            revoked.insert((partition.topic().to_owned(), partition.partition()));
        }
    }

    /// Empties the set, returning what it held.
    pub(crate) fn take(&self) -> Vec<(String, i32)> {
        let mut revoked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        revoked.drain().collect()
    }
}

/// The partitions assigned to a member that it hasn't marked since, by topic,
/// with the assignment that gave each, so their first mark can be committed
/// at once.
#[derive(Default)]
pub(crate) struct Unmarked(Mutex<Assignments>);

#[derive(Default)]
struct Assignments {
    /// Counts the assignments so far.
    latest: u64,
    unmarked: HashMap<String, HashMap<i32, u64>>,
}

impl Unmarked {
    fn assign(&self, partitions: &TopicPartitionList) {
        let mut assignments = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        assignments.latest += 1;
        let latest = assignments.latest;
        for partition in partitions.elements() {
            assignments
                .unmarked
                .entry(partition.topic().to_owned())
                .or_default()
                .insert(partition.partition(), latest);
        }
    }

    fn revoke(&self, partitions: &TopicPartitionList) {
        let mut assignments = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for partition in partitions.elements() {
            if let Some(topic) = assignments.unmarked.get_mut(partition.topic()) {
                topic.remove(&partition.partition());
            }
        }
        assignments
            .unmarked
            .retain(|_, partitions| !partitions.is_empty());
    }

    fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unmarked
            .clear();
    }

    /// The latest assignment, read before a mark is stored and passed to
    /// [`Self::first_mark`].
    pub(crate) fn latest(&self) -> u64 {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).latest
    }

    /// Whether `topic`'s `partition` was not marked since it was assigned,
    /// counting this mark from now on. A mark stored before the partition's
    /// assignment (`marked_during` older than it), by a task still holding a
    /// record from before a loss, is not its first.
    pub(crate) fn first_mark(&self, topic: &str, partition: i32, marked_during: u64) -> bool {
        let mut assignments = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(partitions) = assignments.unmarked.get_mut(topic) else {
            return false;
        };
        if partitions
            .get(&partition)
            .is_none_or(|assigned| *assigned > marked_during)
        {
            return false;
        }
        partitions.remove(&partition);
        if partitions.is_empty() {
            assignments.unmarked.remove(topic);
        }
        true
    }
}

/// [`OFFSET_RESETS`] on the global meter provider. Build it after the
/// process installs its provider, as consumers are.
pub(crate) fn offset_resets_counter() -> Counter<u64> {
    opentelemetry::global::meter("kafka_util")
        .u64_counter(OFFSET_RESETS)
        .with_description("Consumer partition positions reset after an error, such as out of range")
        .build()
}

/// The topic of a librdkafka offset reset warning:
/// `[thrd:<thread>]: <topic> [<partition>]: offset reset ...`.
fn reset_topic(message: &str) -> Option<&str> {
    use nom::{
        Parser as _,
        bytes::complete::{tag, take_until},
        character::complete::digit1,
        combinator::opt,
        sequence::{preceded, terminated},
    };

    preceded(
        opt((tag("[thrd:"), take_until("]: "), tag("]: "))),
        terminated(
            take_until::<_, _, nom::error::Error<&str>>(" ["),
            (tag(" ["), digit1, tag("]: offset reset")),
        ),
    )
    .parse(message)
    .ok()
    .map(|(_, topic)| topic)
}

impl<C: ClientContext> ClientContext for StatisticsContext<C> {
    const ENABLE_REFRESH_OAUTH_TOKEN: bool = C::ENABLE_REFRESH_OAUTH_TOKEN;

    fn log(&self, level: RDKafkaLogLevel, facility: &str, message: &str) {
        let warning_or_worse = matches!(
            level,
            RDKafkaLogLevel::Emerg
                | RDKafkaLogLevel::Alert
                | RDKafkaLogLevel::Critical
                | RDKafkaLogLevel::Error
                | RDKafkaLogLevel::Warning
        );
        if warning_or_worse && facility == OFFSET_FACILITY {
            let tags: Vec<_> = reset_topic(message)
                .map(|topic| KeyValue::new("topic", topic.to_owned()))
                .into_iter()
                .collect();
            self.offset_resets.add(1, &tags);
        }
        self.inner.log(level, facility, message);
    }

    fn error(&self, error: KafkaError, reason: &str) {
        self.inner.error(error, reason);
    }

    fn stats(&self, statistics: Statistics) {
        if let Some(observer) = &self.observer {
            observer(&statistics);
        }
    }

    fn generate_oauth_token(
        &self,
        config: Option<&str>,
    ) -> Result<OAuthToken, Box<dyn std::error::Error>> {
        self.inner.generate_oauth_token(config)
    }
}

/// A commit the broker refused, in whole or for some partitions.
#[derive(Debug, PartialEq)]
pub(crate) struct CommitFailure {
    /// The error of the whole commit, when it failed as a whole.
    pub(crate) error: Option<KafkaError>,
    /// How many partitions the commit carried.
    pub(crate) partitions: usize,
    /// How many of them the broker refused.
    pub(crate) refused: usize,
    /// The first [`LOGGED_REFUSALS`] refused partitions, as
    /// `topic/partition@offset: error`.
    pub(crate) refusals: Vec<String>,
}

/// How many refused partitions a commit warning names.
const LOGGED_REFUSALS: usize = 10;

/// What a commit result says went wrong. A commit with no new marks to
/// commit is not a failure.
pub(crate) fn commit_failure(
    result: &KafkaResult<()>,
    offsets: &TopicPartitionList,
) -> Option<CommitFailure> {
    let elements = offsets.elements();
    let refused = elements
        .iter()
        .filter(|partition| partition.error().is_err())
        .count();
    let refusals = elements
        .iter()
        .filter_map(|partition| {
            let error = partition.error().err()?;
            Some(format!(
                "{}/{}@{:?}: {error}",
                partition.topic(),
                partition.partition(),
                partition.offset()
            ))
        })
        .take(LOGGED_REFUSALS)
        .collect();
    let error = match result {
        Ok(()) => None,
        Err(KafkaError::ConsumerCommit(RDKafkaErrorCode::NoOffset)) => return None,
        Err(error) => Some(error.clone()),
    };
    (error.is_some() || refused > 0).then_some(CommitFailure {
        error,
        partitions: elements.len(),
        refused,
        refusals,
    })
}

// Both supported inner contexts use the default rebalance callbacks, so
// recording revocations here replaces nothing of theirs.
impl<C: ConsumerContext> ConsumerContext for StatisticsContext<C> {
    /// Records the partitions a rebalance assigns, not marked yet, and those
    /// it takes away; an error rebalance unassigns them all. The client
    /// forgets their marks.
    fn pre_rebalance(&self, consumer: &BaseConsumer<Self>, rebalance: &Rebalance<'_>) {
        match rebalance {
            Rebalance::Assign(partitions) => self.unmarked.assign(partitions),
            Rebalance::Revoke(partitions) => {
                self.revoked.insert(partitions);
                self.unmarked.revoke(partitions);
            }
            Rebalance::Error(_) => {
                if let Ok(assignment) = consumer.assignment() {
                    self.revoked.insert(&assignment);
                }
                self.unmarked.clear();
            }
        }
    }

    /// Commits of marks run on the client's timer, on revocation and on close,
    /// where no caller sees their result: a refused one is logged here, and its
    /// marks are committed by a later commit or read again by the next owner.
    /// A close commit's result can go unlogged: rust-rdkafka stops serving
    /// callbacks once the client reports it closed.
    fn commit_callback(&self, result: KafkaResult<()>, offsets: &TopicPartitionList) {
        if let Some(failure) = commit_failure(&result, offsets) {
            tracing::warn!(
                error = ?failure.error,
                partitions = failure.partitions,
                refused_partitions = failure.refused,
                refusals = ?failure.refusals,
                "Kafka refused a commit of marked records"
            );
        }
        self.inner.commit_callback(result, offsets);
    }
}

#[cfg(test)]
mod test;
