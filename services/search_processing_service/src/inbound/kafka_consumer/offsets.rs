//! Records the consumer has taken but not finished, and how far each
//! partition can be marked handled. A partition's mark is its first record no
//! worker started, so the group's committed offset (the mark, committed every
//! second, on revocation and when the consumer closes) redelivers what was
//! still queued after a stop, a rebalance or a crash. A record a worker had
//! started is never marked back to: if it hangs or kills its worker,
//! redelivering it on every stop would repeat that forever. Workers finish
//! records out of partition order, since a partition's records spread across
//! workers by ordering key, so a mark can trail records already finished.

use std::collections::{BTreeMap, HashMap, HashSet, btree_map::Entry, hash_map};

#[cfg(test)]
mod test;

/// A Kafka record's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct RecordPosition {
    pub(super) topic: &'static str,
    pub(super) partition: i32,
    pub(super) offset: i64,
}

impl std::fmt::Display for RecordPosition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}@{}", self.topic, self.partition, self.offset)
    }
}

/// What a worker reports about a record it took from its channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkerReport {
    Started(RecordPosition),
    Done(RecordPosition),
}

/// Open deliveries of one record, and how many of them a worker started.
#[derive(Debug, Default, Clone, Copy)]
struct OpenRecord {
    deliveries: u32,
    started: u32,
    /// The record's Kafka timestamp, in Unix milliseconds, if it has one.
    produced_at_ms: Option<i64>,
}

/// A record's offset and Kafka timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RecordTime {
    pub(super) offset: i64,
    pub(super) produced_at_ms: Option<i64>,
}

/// Unfinished records per partition. A partition leaves the ledger once its
/// last open record finishes, so it never holds state for partitions this
/// consumer has lost, apart from the newest record it received on each.
#[derive(Debug, Default)]
pub(super) struct OffsetLedger {
    /// A rebalance can deliver a record again while the first delivery is
    /// still open, so each offset counts its deliveries.
    open: HashMap<(&'static str, i32), BTreeMap<i64, OpenRecord>>,
    newest_received: HashMap<(&'static str, i32), RecordTime>,
    /// The highest mark taken for each partition. A mark never moves back:
    /// the client commits only a higher one, and closing it hung after a
    /// lower one.
    marked: HashMap<(&'static str, i32), i64>,
    /// Partitions changed since marks were last taken.
    changed: HashSet<(&'static str, i32)>,
}

impl OffsetLedger {
    /// Marks a record taken; it stays open until a worker finishes it or its
    /// handoff skips it.
    pub(super) fn received(&mut self, position: RecordPosition, produced_at_ms: Option<i64>) {
        let record = self
            .open
            .entry((position.topic, position.partition))
            .or_default()
            .entry(position.offset)
            .or_default();
        record.deliveries += 1;
        record.produced_at_ms = record.produced_at_ms.or(produced_at_ms);
        self.newest_received.insert(
            (position.topic, position.partition),
            RecordTime {
                offset: position.offset,
                produced_at_ms,
            },
        );
        self.changed.insert((position.topic, position.partition));
    }

    /// Applies a worker's report.
    pub(super) fn report(&mut self, report: WorkerReport) {
        match report {
            WorkerReport::Started(position) => self.started(position),
            WorkerReport::Done(position) => self.finished(position),
        }
    }

    /// Marks one delivery of a record started by a worker.
    pub(super) fn started(&mut self, position: RecordPosition) {
        if let Some(record) = self
            .open
            .get_mut(&(position.topic, position.partition))
            .and_then(|open| open.get_mut(&position.offset))
        {
            record.started = (record.started + 1).min(record.deliveries);
        }
        self.changed.insert((position.topic, position.partition));
    }

    /// Marks a delivery a worker started as finished, whatever its outcome.
    pub(super) fn finished(&mut self, position: RecordPosition) {
        self.close(position, |record| {
            record.started = record.started.saturating_sub(1);
        });
    }

    /// Marks a delivery finished at handoff, without a worker: coalesced,
    /// irrelevant to the index, or malformed.
    pub(super) fn skipped(&mut self, position: RecordPosition) {
        self.close(position, |_| {});
    }

    fn close(&mut self, position: RecordPosition, release: impl FnOnce(&mut OpenRecord)) {
        self.changed.insert((position.topic, position.partition));
        let hash_map::Entry::Occupied(mut partition) =
            self.open.entry((position.topic, position.partition))
        else {
            return;
        };
        if let Entry::Occupied(mut open) = partition.get_mut().entry(position.offset) {
            let record = open.get_mut();
            release(record);
            record.deliveries = record.deliveries.saturating_sub(1);
            record.started = record.started.min(record.deliveries);
            if record.deliveries == 0 {
                open.remove();
            }
        }
        if partition.get().is_empty() {
            partition.remove();
        }
    }

    /// The marks that moved up since the last call: for each changed
    /// partition, the offset of its first record no worker has started, or
    /// the one after the newest received when none is queued. An offset with
    /// any started delivery is never a mark, even when a second delivery of
    /// it is queued, since Kafka cannot replay one delivery without the
    /// other. Started records at later offsets are replayed from the mark.
    pub(super) fn take_marks(&mut self) -> Vec<RecordPosition> {
        let mut marks = Vec::new();
        for key in std::mem::take(&mut self.changed) {
            let Some(offset) = self.resume_point(key) else {
                continue;
            };
            match self.marked.entry(key) {
                hash_map::Entry::Occupied(marked) if *marked.get() >= offset => continue,
                hash_map::Entry::Occupied(mut marked) => {
                    marked.insert(offset);
                }
                hash_map::Entry::Vacant(marked) => {
                    marked.insert(offset);
                }
            }
            marks.push(RecordPosition {
                topic: key.0,
                partition: key.1,
                offset,
            });
        }
        marks.sort_by_key(|mark| (mark.topic, mark.partition));
        marks
    }

    /// Forgets the mark taken for `mark`'s partition after the client refused
    /// to store it. It refuses a partition this member no longer owns and
    /// forgets the marks it stored there, so if the partition comes back its
    /// mark may start below the one refused.
    pub(super) fn mark_refused(&mut self, mark: RecordPosition) {
        if let hash_map::Entry::Occupied(marked) = self.marked.entry((mark.topic, mark.partition))
            && *marked.get() == mark.offset
        {
            marked.remove();
        }
    }

    /// Where the partition's next owner must start reading.
    fn resume_point(&self, key: (&'static str, i32)) -> Option<i64> {
        self.open.get(&key).and_then(first_queued).or_else(|| {
            self.newest_received
                .get(&key)
                .map(|newest| newest.offset + 1)
        })
    }

    /// Records a worker started and did not finish below their partition's
    /// mark, so a stop does not redeliver them. The mark is the higher of the
    /// first queued record and the mark already taken, since a mark never
    /// moves back: a record queued again below it (a second delivery of one
    /// that finished) does not hold it there.
    pub(super) fn cut_off(&self) -> Vec<RecordPosition> {
        self.below_mark(|record, below| record.started > 0 && below)
    }

    /// Records no worker has started at or above their partition's mark,
    /// which a stop redelivers.
    pub(super) fn redelivered(&self) -> Vec<RecordPosition> {
        self.below_mark(|record, below| record.started == 0 && !below)
    }

    /// The open records `keep` picks, given whether each is below its
    /// partition's mark (every record is when nothing marks the partition).
    fn below_mark(&self, keep: impl Fn(&OpenRecord, bool) -> bool) -> Vec<RecordPosition> {
        let mut positions: Vec<RecordPosition> = self
            .open
            .iter()
            .flat_map(|(&(topic, partition), open)| {
                let mark = match (first_queued(open), self.marked.get(&(topic, partition))) {
                    (Some(queued), Some(&marked)) => Some(queued.max(marked)),
                    (queued, marked) => queued.or(marked.copied()),
                };
                open.iter()
                    .filter(|&(&offset, record)| {
                        keep(record, mark.is_none_or(|mark| offset < mark))
                    })
                    .map(move |(&offset, _)| RecordPosition {
                        topic,
                        partition,
                        offset,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        positions.sort_by_key(|position| (position.topic, position.partition, position.offset));
        positions
    }

    /// The partition's lowest record not finished yet, started or not.
    pub(super) fn oldest_open(&self, topic: &'static str, partition: i32) -> Option<RecordTime> {
        let (&offset, record) = self.open.get(&(topic, partition))?.first_key_value()?;
        Some(RecordTime {
            offset,
            produced_at_ms: record.produced_at_ms,
        })
    }

    /// The partition's most recently received record, finished or not.
    pub(super) fn newest_received(
        &self,
        topic: &'static str,
        partition: i32,
    ) -> Option<RecordTime> {
        self.newest_received.get(&(topic, partition)).copied()
    }

    /// Records a worker started and did not finish: a stop does not
    /// redeliver them.
    pub(super) fn started_unfinished(&self) -> Vec<RecordPosition> {
        self.positions(|record| record.started > 0)
    }

    /// Records no worker has started.
    pub(super) fn queued(&self) -> Vec<RecordPosition> {
        self.positions(|record| record.started == 0)
    }

    fn positions(&self, keep: impl Fn(&OpenRecord) -> bool) -> Vec<RecordPosition> {
        let mut positions: Vec<RecordPosition> = self
            .open
            .iter()
            .flat_map(|(&(topic, partition), open)| {
                open.iter()
                    .filter(|(_, record)| keep(record))
                    .map(move |(&offset, _)| RecordPosition {
                        topic,
                        partition,
                        offset,
                    })
            })
            .collect();
        positions.sort_by_key(|position| (position.topic, position.partition, position.offset));
        positions
    }
}

/// The offset of a partition's first record no worker has started.
fn first_queued(open: &BTreeMap<i64, OpenRecord>) -> Option<i64> {
    open.iter()
        .find(|(_, record)| record.started == 0)
        .map(|(&offset, _)| offset)
}
