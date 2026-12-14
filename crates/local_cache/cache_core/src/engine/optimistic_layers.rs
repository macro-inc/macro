//! Ordered optimistic state and the per-key indexes derived from it.
//! Keep only deltas here: a durable base can change or leave the hot tier.

use super::*;

#[derive(Default)]
pub(super) struct OptimisticLayers {
    layers: Vec<OptimisticLayer>,
    updates: HashMap<EntityKey<'static>, Record>,
    identities: HashMap<EntityKey<'static>, Uuid>,
}

impl std::ops::Deref for OptimisticLayers {
    type Target = [OptimisticLayer];

    fn deref(&self) -> &Self::Target {
        &self.layers
    }
}

impl From<Vec<OptimisticLayer>> for OptimisticLayers {
    fn from(layers: Vec<OptimisticLayer>) -> Self {
        let mut state = Self::default();
        for layer in layers {
            state.push(layer);
        }
        state
    }
}

impl OptimisticLayers {
    /// Queue leases and retries can change without changing an overlay.
    /// Check the durable source as well as order: a peer can retire an
    /// overlay in place, or replace a UUID with a fresh queue entry.
    pub(super) fn reusable(&self, queued: &[QueuedMutation]) -> bool {
        self.len() == queued.len()
            && self.iter().zip(queued).all(|(layer, row)| {
                layer.id == row.id
                    && layer.uuid == row.uuid
                    && layer.superseded == row.superseded
                    && layer.reusable_source.as_ref() == Some(&row.optimistic.optimistic_data_json)
            })
    }

    /// Publish only after storage accepts the strict head's claim. A plain
    /// queue has no identity bindings and only the head's keys need rebasing.
    pub(super) fn settle_head(&mut self, replacement: Option<Vec<OptimisticLayer>>) {
        if let Some(layers) = replacement {
            *self = layers.into();
            return;
        }
        let head = self.layers.remove(0);
        for key in head.updates.keys() {
            self.updates.remove(key);
            for update in self
                .layers
                .iter()
                .filter_map(|layer| layer.updates.get(key))
            {
                self.updates
                    .entry(key.clone())
                    .or_default()
                    .merge(update.clone());
            }
        }
    }
    pub(super) fn push(&mut self, layer: OptimisticLayer) {
        merge_updates_into_effective(&mut self.updates, &layer.updates);
        for key in &layer.identity_keys {
            self.identities.insert(key.clone(), layer.uuid);
        }
        self.layers.push(layer);
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn pending_uuid(&self, key: &EntityKey<'static>) -> Option<Uuid> {
        self.identities.get(key).copied()
    }
}

/// A single read's working set. Only durable records can be promoted to hot.
pub(super) struct ReadBatch<'a> {
    hot: &'a HotTier,
    updates: &'a HashMap<EntityKey<'static>, Record>,
    pub(super) fetched: HashMap<EntityKey<'static>, Record>,
    composed: HashMap<EntityKey<'static>, Record>,
    absent: BTreeSet<EntityKey<'static>>,
}

impl RecordSource for ReadBatch<'_> {
    fn get(&self, key: &EntityKey<'static>) -> Option<&Record> {
        if self.updates.contains_key(key) {
            // Pause the walk on first access, even for a hot base. Only
            // records the walk reaches need an owned composition.
            return self.composed.get(key);
        }
        self.fetched.get(key).or_else(|| self.hot.peek(key))
    }
}

impl<'a> ReadBatch<'a> {
    pub(super) fn new(hot: &'a HotTier, layers: &'a OptimisticLayers) -> Self {
        Self {
            hot,
            updates: &layers.updates,
            fetched: HashMap::new(),
            composed: HashMap::new(),
            absent: BTreeSet::new(),
        }
    }

    pub(super) async fn resolve<S: Storage>(
        &mut self,
        storage: &S,
        missing: BTreeSet<EntityKey<'static>>,
    ) -> Result<bool, EngineError<S::Error>> {
        let mut progress = false;
        let mut cold = Vec::new();
        for key in missing {
            if self.absent.contains(&key) {
                continue;
            }
            if let Some(base) = self.hot.peek(&key) {
                let mut record = base.clone();
                record.merge(self.updates[&key].clone());
                self.composed.insert(key, record);
                progress = true;
            } else {
                cold.push(key);
            }
        }
        if cold.is_empty() {
            return Ok(progress);
        }

        let records = storage
            .get_batch(&cold)
            .await
            .map_err(EngineError::Storage)?;
        for (key, base) in cold.into_iter().zip(records) {
            if let Some(update) = self.updates.get(&key) {
                let mut record = base.clone().unwrap_or_default();
                record.merge(update.clone());
                self.composed.insert(key.clone(), record);
            } else if base.is_none() {
                self.absent.insert(key.clone());
            }
            if let Some(base) = base {
                self.fetched.insert(key, base);
            }
        }
        Ok(true)
    }
}
