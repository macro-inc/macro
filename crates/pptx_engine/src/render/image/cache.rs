//! Decoded pictures, and pictures prepared for drawing (effects applied,
//! bordered), kept by part with a byte budget: the least recently used
//! leave first. A browser tab's wasm memory never shrinks, so the budget
//! also bounds what decoding pictures leaves behind.

use crate::render::scene::Raster;
use std::collections::HashMap;
use std::sync::Arc;

/// The cache's byte budget: about nine 3000×2000 photos decoded and
/// prepared. A picture larger than the budget is still kept, alone.
pub(crate) const IMAGE_CACHE_BYTES: usize = 256 * 1024 * 1024;

/// One picture of a part: decoded as stored, or prepared for drawing.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct ImageKey {
    pub part: String,
    /// Empty for the decoded picture; otherwise what was done to it.
    pub variant: String,
}

impl ImageKey {
    /// The decoded picture of `part`.
    pub fn decoded(part: &str) -> Self {
        Self {
            part: part.to_owned(),
            variant: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    /// `None`: the part couldn't be decoded.
    image: Option<Arc<Raster>>,
    /// Pictures the entry was made from, kept alive so a key naming them by
    /// address never matches a different picture.
    pins: Vec<Arc<Raster>>,
    bytes: usize,
    used: u64,
}

/// Pictures by part and variant, least recently used evicted past the budget.
#[derive(Clone, Debug)]
pub(crate) struct ImageCache {
    entries: HashMap<ImageKey, Entry>,
    /// Each decoded part's width and height, kept after its picture leaves,
    /// so a cached prepared picture can be drawn without decoding again.
    sizes: HashMap<String, (u32, u32)>,
    bytes: usize,
    budget: usize,
    clock: u64,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::with_budget(IMAGE_CACHE_BYTES)
    }
}

impl ImageCache {
    pub fn with_budget(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            sizes: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
        }
    }

    /// The cached picture (`Some(None)`: known undecodable), marking it used.
    pub fn get(&mut self, key: &ImageKey) -> Option<Option<Arc<Raster>>> {
        self.clock += 1;
        let clock = self.clock;
        self.entries.get_mut(key).map(|e| {
            e.used = clock;
            e.image.clone()
        })
    }

    pub fn contains(&self, key: &ImageKey) -> bool {
        self.entries.contains_key(key)
    }

    /// Keeps `image`, then evicts the least recently used others while the
    /// cache is over budget.
    pub fn insert(&mut self, key: ImageKey, image: Option<Arc<Raster>>) {
        self.insert_pinned(key, image, Vec::new());
    }

    /// [`Self::insert`], keeping `pins` alive as long as the entry.
    pub fn insert_pinned(
        &mut self,
        key: ImageKey,
        image: Option<Arc<Raster>>,
        pins: Vec<Arc<Raster>>,
    ) {
        self.clock += 1;
        if let (true, Some(r)) = (key.variant.is_empty(), &image) {
            self.sizes.insert(key.part.clone(), (r.width, r.height));
        }
        let bytes = image.as_ref().map_or(0, |r| r.pixels.len());
        if let Some(old) = self.entries.insert(
            key.clone(),
            Entry {
                image,
                pins,
                bytes,
                used: self.clock,
            },
        ) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
        while self.bytes > self.budget {
            let Some(oldest) = self
                .entries
                .iter()
                .filter(|(k, e)| **k != key && e.bytes > 0)
                .min_by_key(|(_, e)| e.used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(e) = self.entries.remove(&oldest) {
                self.bytes -= e.bytes;
            }
        }
    }

    /// Width and height of `part`'s decoded picture, once it has been decoded.
    pub fn size(&self, part: &str) -> Option<(u32, u32)> {
        self.sizes.get(part).copied()
    }

    /// Forgets every picture of `part`.
    pub fn forget(&mut self, part: &str) {
        self.sizes.remove(part);
        let bytes = &mut self.bytes;
        self.entries.retain(|k, e| {
            let keep = k.part != part;
            if !keep {
                *bytes -= e.bytes;
            }
            keep
        });
    }

    /// Copies `from`'s pictures of the parts `same` accepts that this cache
    /// lacks (used when an edit swaps in a new presentation state).
    pub fn carry(&mut self, from: &ImageCache, same: impl Fn(&str) -> bool) {
        let mut entries: Vec<(&ImageKey, &Entry)> = from.entries.iter().collect();
        entries.sort_by_key(|(_, e)| e.used);
        for (key, e) in entries {
            if !self.contains(key) && same(&key.part) {
                self.insert_pinned(key.clone(), e.image.clone(), e.pins.clone());
            }
        }
        for (part, size) in &from.sizes {
            if same(part) {
                self.sizes.entry(part.clone()).or_insert(*size);
            }
        }
    }

    /// Bytes of pixels held.
    #[cfg(test)]
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod test;
