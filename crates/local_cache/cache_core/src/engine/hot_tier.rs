//! The hot tier: decoded records kept in memory, least recently used first
//! out, bounded by both a record count and an estimate of the heap bytes the
//! records hold.
//!
//! A record count alone bounds nothing on an account whose records are
//! large: a decoded record's field map is a `BTreeMap` of strings and values,
//! whose nodes cost far more than the record's encoded size, and an email
//! thread or a channel with many members runs to tens of kilobytes. The byte
//! budget holds the tier to a size whatever the records are. Every record in
//! the tier is also in storage, so evicting one, or turning away one larger
//! than the budget, costs only a decode on the next read.
use crate::value::{CacheValue, EntityKey, FieldKey, Record};
use lru::LruCache;
use std::collections::BTreeMap;
use std::mem::size_of;
use std::num::NonZeroUsize;

/// Heap bytes the hot tier keeps decoded when the host names no budget.
///
/// A cold start on a large account held about 16 KB per decoded record, so
/// 10,000 records came to about 160 MB of the app process; this keeps it to
/// a fifth of that.
pub const DEFAULT_HOT_BYTES: usize = 32 * 1024 * 1024;

/// Entries a `BTreeMap` node holds when full (`std`'s `B` is 6: `2 * B - 1`).
const BTREE_NODE_ENTRIES: usize = 11;

/// What the allocator rounds a request up to.
const ALLOCATION_QUANTUM: usize = 16;

/// Bounded LRU of decoded records, keyed by entity.
pub(crate) struct HotTier {
    records: LruCache<EntityKey<'static>, Weighed>,
    bytes: usize,
    budget: usize,
}

/// A record and the heap bytes [`record_weight`] estimated for it when it
/// went in.
struct Weighed {
    record: Record,
    weight: usize,
}

impl HotTier {
    /// A tier of at most `capacity` records and about `budget` heap bytes.
    pub(crate) fn new(capacity: NonZeroUsize, budget: usize) -> Self {
        HotTier {
            records: LruCache::new(capacity),
            bytes: 0,
            budget,
        }
    }

    /// Changes the byte budget, evicting what no longer fits.
    pub(crate) fn set_budget(&mut self, budget: usize) {
        self.budget = budget;
        self.evict_over_budget();
    }

    pub(crate) fn contains(&self, key: &EntityKey<'static>) -> bool {
        self.records.contains(key)
    }

    /// The record, without refreshing its recency.
    pub(crate) fn peek(&self, key: &EntityKey<'static>) -> Option<&Record> {
        self.records.peek(key).map(|weighed| &weighed.record)
    }

    /// The record, made the most recently used.
    pub(crate) fn get(&mut self, key: &EntityKey<'static>) -> Option<&Record> {
        self.records.get(key).map(|weighed| &weighed.record)
    }

    /// Puts `record` in as the most recently used, evicting the least
    /// recently used until the tier is within its count and byte budget. A
    /// record heavier than the whole budget is not kept, and takes any older
    /// copy of itself out with it.
    pub(crate) fn put(&mut self, key: EntityKey<'static>, record: Record) {
        let weight = record_weight(&key, &record);
        if weight > self.budget {
            self.pop(&key);
            return;
        }
        self.bytes += weight;
        // `push` hands back the entry it replaced or evicted.
        if let Some((_, out)) = self.records.push(key, Weighed { record, weight }) {
            self.bytes -= out.weight;
        }
        self.evict_over_budget();
    }

    /// Takes the record out.
    pub(crate) fn pop(&mut self, key: &EntityKey<'static>) -> Option<Record> {
        let weighed = self.records.pop(key)?;
        self.bytes -= weighed.weight;
        Some(weighed.record)
    }

    /// Drops every record.
    pub(crate) fn clear(&mut self) {
        self.records.clear();
        self.bytes = 0;
    }

    /// How many records the tier holds.
    pub(crate) fn len(&self) -> usize {
        self.records.len()
    }

    /// The estimated heap bytes the tier holds.
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    fn evict_over_budget(&mut self) {
        while self.bytes > self.budget {
            let Some((_, out)) = self.records.pop_lru() else {
                break;
            };
            self.bytes -= out.weight;
        }
    }
}

/// Estimated heap bytes `record` holds in the hot tier under `key`: the
/// tier's entry, the key's text, and the record's field map with everything
/// it owns. Counts what a decoded record allocates (field maps built from
/// sorted entries fill their nodes); a map grown by inserts has emptier
/// nodes, and costs up to twice this for its nodes alone.
pub fn record_weight(key: &EntityKey<'static>, record: &Record) -> usize {
    // The LRU's boxed node (key, value and two links) and its hash slot.
    let entry = allocation(size_of::<EntityKey<'static>>() + size_of::<Weighed>() + 2 * 8) + 16;
    entry + allocation(key.as_ref().len()) + fields(&record.fields)
}

fn fields(map: &BTreeMap<FieldKey, CacheValue>) -> usize {
    // A leaf: its parent link, two `u16` counters and the entry arrays; an
    // internal node adds a link to each of its children.
    let leaf = 8 + 2 * 2 + BTREE_NODE_ENTRIES * (size_of::<FieldKey>() + size_of::<CacheValue>());
    let internal = leaf + (BTREE_NODE_ENTRIES + 1) * 8;
    let mut nodes = map.len().div_ceil(BTREE_NODE_ENTRIES);
    let mut bytes = nodes * allocation(leaf);
    while nodes > 1 {
        nodes = nodes.div_ceil(BTREE_NODE_ENTRIES + 1);
        bytes += nodes * allocation(internal);
    }
    map.iter().fold(bytes, |bytes, (key, value)| {
        bytes + allocation(key.capacity()) + owned(value)
    })
}

/// Heap bytes `value` owns beyond its own inline size.
fn owned(value: &CacheValue) -> usize {
    match value {
        CacheValue::Null | CacheValue::Bool(_) | CacheValue::Number(_) => 0,
        CacheValue::String(text) | CacheValue::Opaque(text) => allocation(text.capacity()),
        CacheValue::Ref(key) => allocation(key.as_ref().len()),
        CacheValue::Object(map) => fields(map),
        CacheValue::List(items) => items.iter().fold(
            allocation(items.capacity() * size_of::<CacheValue>()),
            |bytes, item| bytes + owned(item),
        ),
    }
}

/// Bytes an allocation of `bytes` takes; none for an empty one.
fn allocation(bytes: usize) -> usize {
    bytes.next_multiple_of(ALLOCATION_QUANTUM)
}

#[cfg(test)]
mod test;
