//! Records the consumer has taken but not finished, and how far each
//! partition can be marked handled. A partition's mark is its first record no
//! worker started, so the group's committed offset (the mark, committed every
//! second, on revocation and when the consumer closes) redelivers what was
//! still queued after a stop, a rebalance or a crash. A record a worker had
//! started is never marked back to: if it hangs or kills its worker,
//! redelivering it on every stop would repeat that forever. Workers finish
//! records out of partition order, since a partition's records spread across
//! workers by ordering key, so a mark can trail records already finished.
//!
//! When the member loses a partition, the client forgets its marks there and
//! whoever gets the partition next, this member included, reads from the
//! group's committed offset. The ledger then forgets the partition's mark and
//! newest record, and keeps the records still open in the workers apart:
//! they finish as before, but never mark the partition below where it came
//! back to this member, since the group's commit had passed them. While one
//! of them is still queued it holds the mark like any queued record, at
//! most down to there, since a reread coalesced behind it relies on it; and
//! one still running is never marked back to.
//!
//! A queued delivery of a record another delivery of which started holds
//! the mark past the record, at the first later offset no worker is
//! processing ([`hold`]).

use std::borrow::Cow;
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
/// consumer has lost, apart from the newest record it received on each until
/// it hears of the loss.
#[derive(Debug, Default)]
pub(super) struct OffsetLedger {
    /// A rebalance can deliver a record again while the first delivery is
    /// still open, so each offset counts its deliveries.
    open: HashMap<(&'static str, i32), BTreeMap<i64, OpenRecord>>,
    /// Records received before their partition was last lost, still open in
    /// the workers. A worker takes a record's deliveries in the order they
    /// were handed off, since a record's ordering key picks its worker, so a
    /// report for an offset open in both maps is for this one.
    lost: HashMap<(&'static str, i32), BTreeMap<i64, OpenRecord>>,
    /// The first offset received on each partition since it was last
    /// assigned to this member: the group's committed offset then.
    assigned_from: HashMap<(&'static str, i32), i64>,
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
        self.assigned_from
            .entry((position.topic, position.partition))
            .or_insert(position.offset);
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
        let unstarted_lost = self
            .lost
            .get(&(position.topic, position.partition))
            .and_then(|open| open.get(&position.offset))
            .is_some_and(|record| record.started < record.deliveries);
        let records = if unstarted_lost {
            &mut self.lost
        } else {
            &mut self.open
        };
        if let Some(record) = records
            .get_mut(&(position.topic, position.partition))
            .and_then(|open| open.get_mut(&position.offset))
        {
            record.started = (record.started + 1).min(record.deliveries);
        }
        self.changed.insert((position.topic, position.partition));
    }

    /// Marks a delivery a worker started as finished, whatever its outcome.
    pub(super) fn finished(&mut self, position: RecordPosition) {
        let started_lost = self
            .lost
            .get(&(position.topic, position.partition))
            .and_then(|open| open.get(&position.offset))
            .is_some_and(|record| record.started > 0);
        let release = |record: &mut OpenRecord| {
            record.started = record.started.saturating_sub(1);
        };
        if started_lost {
            close(&mut self.lost, position, release);
        } else {
            close(&mut self.open, position, release);
        }
        self.changed.insert((position.topic, position.partition));
    }

    /// Marks a delivery finished at handoff, without a worker: coalesced,
    /// irrelevant to the index, or malformed. It is the delivery just
    /// received, or the one kept from before a loss if the partition was
    /// lost in between (rebalances run only while receiving, so it never
    /// is now).
    pub(super) fn skipped(&mut self, position: RecordPosition) {
        if !close(&mut self.open, position, |_| {}) {
            close(&mut self.lost, position, |_| {});
        }
        self.changed.insert((position.topic, position.partition));
    }

    /// Forgets the partition's mark and newest record after the member lost
    /// it, and keeps its open records apart until they finish.
    pub(super) fn revoked(&mut self, topic: &'static str, partition: i32) {
        let key = (topic, partition);
        if let Some(open) = self.open.remove(&key) {
            let lost = self.lost.entry(key).or_default();
            for (offset, record) in open {
                let kept = lost.entry(offset).or_default();
                kept.deliveries += record.deliveries;
                kept.started += record.started;
                kept.produced_at_ms = kept.produced_at_ms.or(record.produced_at_ms);
            }
        }
        self.marked.remove(&key);
        self.newest_received.remove(&key);
        self.assigned_from.remove(&key);
        self.changed.remove(&key);
    }

    /// The marks that moved up since the last call: for each changed
    /// partition, where its next owner must start reading
    /// ([`Self::resume_point`]). Started records at later offsets are
    /// replayed from the mark.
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

    /// Where the partition's next owner must start reading, while this
    /// member owns it: where its first queued delivery holds it
    /// ([`hold`]), else the offset after the newest received, but never
    /// below where the partition came back to this member nor on a record a
    /// worker is processing.
    fn resume_point(&self, key: (&'static str, i32)) -> Option<i64> {
        let from = *self.assigned_from.get(&key)?;
        let records = self.records(key);
        let start = hold(&records).or_else(|| {
            self.newest_received
                .get(&key)
                .map(|newest| newest.offset + 1)
        })?;
        Some(past_started(&records, start.max(from)))
    }

    /// Records a worker started and did not finish below their partition's
    /// mark, so a stop does not redeliver them unless the close commit fails;
    /// one started before the partition was lost counts once it was
    /// delivered again here. Records of a partition the member lost are
    /// otherwise left out: the owner it went to decides what is read again.
    /// The mark is the higher of where the first queued delivery holds it
    /// and the mark already taken, since a mark never moves back: a record
    /// queued again below it (a second delivery of one that finished) does
    /// not hold it there.
    pub(super) fn cut_off(&self) -> Vec<RecordPosition> {
        self.below_mark(|record, below| record.started > 0 && below)
    }

    /// Records no worker has started at or above their partition's mark,
    /// which a stop redelivers. Records of a partition the member lost are
    /// left out.
    pub(super) fn redelivered(&self) -> Vec<RecordPosition> {
        self.below_mark(|record, below| record.started == 0 && !below)
    }

    /// The records `keep` picks, given each one's deliveries here and
    /// before a loss together, and whether it is below its partition's mark.
    /// A record from before a loss counts once the partition came back to
    /// this member and it sits at or past where it came back, since this
    /// member's mark then decides whether it is read again.
    fn below_mark(&self, keep: impl Fn(&OpenRecord, bool) -> bool) -> Vec<RecordPosition> {
        let mut positions: Vec<RecordPosition> = self
            .assigned_from
            .iter()
            .flat_map(|(&key, &from)| {
                let mark = match (self.resume_point(key), self.marked.get(&key)) {
                    (Some(resume), Some(&marked)) => Some(resume.max(marked)),
                    (resume, marked) => resume.or(marked.copied()),
                };
                let open = self.open.get(&key);
                self.records(key)
                    .iter()
                    .filter(|&(offset, record)| {
                        (*offset >= from || open.is_some_and(|open| open.contains_key(offset)))
                            && keep(record, mark.is_none_or(|mark| *offset < mark))
                    })
                    .map(|(&offset, _)| RecordPosition {
                        topic: key.0,
                        partition: key.1,
                        offset,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        positions.sort_by_key(|position| (position.topic, position.partition, position.offset));
        positions
    }

    /// The partition's open records, each with its deliveries from before a
    /// loss added.
    fn records(&self, key: (&'static str, i32)) -> Cow<'_, BTreeMap<i64, OpenRecord>> {
        let open = self.open.get(&key);
        let Some(lost) = self.lost.get(&key) else {
            return open.map_or_else(Cow::default, Cow::Borrowed);
        };
        let mut merged = lost.clone();
        for (&offset, record) in open.into_iter().flatten() {
            let twin = merged.entry(offset).or_default();
            twin.deliveries += record.deliveries;
            twin.started += record.started;
            twin.produced_at_ms = twin.produced_at_ms.or(record.produced_at_ms);
        }
        Cow::Owned(merged)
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

    /// Records a worker started and did not finish, on partitions the member
    /// still owns: a stop does not redeliver them.
    pub(super) fn started_unfinished(&self) -> Vec<RecordPosition> {
        self.positions(|record| record.started > 0)
    }

    /// Records no worker has started, on partitions the member still owns.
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

/// Where a partition's first queued delivery holds its mark: at its
/// offset, or, when another delivery of the same record started, at the
/// first later offset no worker is processing (one finished, skipped, not
/// received yet, or only queued). Kafka cannot replay one delivery without
/// the other, and a started record is never marked back to; either way a
/// reread coalesced behind the queued delivery, at a later offset, is read
/// again.
fn hold(records: &BTreeMap<i64, OpenRecord>) -> Option<i64> {
    let (&offset, record) = records
        .iter()
        .find(|(_, record)| record.started < record.deliveries)?;
    Some(if record.started == 0 {
        offset
    } else {
        past_started(records, offset + 1)
    })
}

/// The first offset from `start` on that no worker is processing.
fn past_started(records: &BTreeMap<i64, OpenRecord>, mut start: i64) -> i64 {
    for (&offset, record) in records.range(start..) {
        if offset != start || record.started == 0 {
            break;
        }
        start += 1;
    }
    start
}

/// Closes one delivery of the record at `position` in `records`, after
/// `release`; returns whether the record was open there.
fn close(
    records: &mut HashMap<(&'static str, i32), BTreeMap<i64, OpenRecord>>,
    position: RecordPosition,
    release: impl FnOnce(&mut OpenRecord),
) -> bool {
    let hash_map::Entry::Occupied(mut partition) =
        records.entry((position.topic, position.partition))
    else {
        return false;
    };
    let Entry::Occupied(mut open) = partition.get_mut().entry(position.offset) else {
        return false;
    };
    let record = open.get_mut();
    release(record);
    record.deliveries = record.deliveries.saturating_sub(1);
    record.started = record.started.min(record.deliveries);
    if record.deliveries == 0 {
        open.remove();
    }
    if partition.get().is_empty() {
        partition.remove();
    }
    true
}
