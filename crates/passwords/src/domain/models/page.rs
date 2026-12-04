//! Paged metadata reads: filters, the opaque keyset cursor and a page.
use super::*;
use base64::Engine;

/// The largest page a caller may ask for.
pub const MAX_PAGE_ITEMS: u16 = vault::MAX_LIST_ITEMS as u16;
/// Longest search text, as for the unpaged list.
pub const MAX_SEARCH_BYTES: usize = 200;
/// Longest cursor text accepted back. A cursor carries at most one name or
/// search (each at most 200 bytes); JSON escapes a control character as six
/// bytes and base64 adds a third, so the largest a valid cursor can encode to
/// stays under 2 KiB. Every cursor this service encodes decodes again.
pub const MAX_CURSOR_BYTES: usize = 4096;

/// Which visible items a page holds and where it starts. Never values.
#[derive(Clone, Debug, Default)]
pub struct ItemQuery {
    /// Name and URL search; empty lists everything visible by name.
    pub search: String,
    /// Only these templates; empty means every template.
    pub kinds: Vec<ItemKind>,
    /// Only items filed in this folder or one under it.
    pub folder: Option<Uuid>,
    /// Only the viewer's own favorites.
    pub favorites_only: bool,
    /// Only items the viewer may manage: its creator, or any for a team admin.
    pub managed_only: bool,
    /// Page size, `1..=MAX_PAGE_ITEMS`.
    pub limit: u16,
    /// Where the previous page of this same query ended.
    pub cursor: Option<ItemCursor>,
}
impl ItemQuery {
    /// The search as the repository matches it: trimmed and lower case.
    pub fn normalized_search(&self) -> String {
        self.search.trim().to_lowercase()
    }
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if self.search.len() > MAX_SEARCH_BYTES || self.limit == 0 || self.limit > MAX_PAGE_ITEMS {
            return Err(Error::Invalid);
        }
        let search = self.normalized_search();
        match &self.cursor {
            None => Ok(()),
            Some(ItemCursor::Name { .. }) if search.is_empty() => Ok(()),
            Some(ItemCursor::Search { search: cursor, .. }) if *cursor == search => Ok(()),
            // A cursor from another search would resume at a meaningless rank.
            Some(_) => Err(Error::Invalid),
        }
    }
}

/// An item's position in a page's order. Without a search, pages run by
/// lower-cased name then id; with one, by the search ranking (contains, then
/// resemblance, then closeness, then newest), the rank carried in the cursor
/// so a page resumes in place even when the item it ended on changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "o", rename_all = "snake_case")]
pub enum ItemCursor {
    /// Name order.
    Name {
        /// Postgres `lower()` of the name, as the index orders it.
        name: String,
        /// Tiebreak.
        id: Uuid,
    },
    /// Search ranking for one normalized search.
    Search {
        /// The normalized search this rank belongs to.
        search: String,
        /// Name or URL contains the search.
        contains: bool,
        /// pg_trgm `word_similarity` of the search to name and URL.
        likeness: f32,
        /// pg_trgm `similarity` of the search to name and URL.
        closeness: f32,
        /// Tiebreak; newer ids sort first.
        id: Uuid,
    },
}
impl ItemCursor {
    /// Opaque text handed to the client.
    pub fn encode(&self) -> String {
        // Serializing this enum cannot fail: strings, floats, a bool and a UUID.
        let json = serde_json::to_vec(self).unwrap_or_default();
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json)
    }
    /// Read a cursor this service encoded; anything else is `Invalid`.
    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_CURSOR_BYTES {
            return Err(Error::Invalid);
        }
        let json = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(text)
            .map_err(|_| Error::Invalid)?;
        let cursor: Self = serde_json::from_slice(&json).map_err(|_| Error::Invalid)?;
        if let Self::Search {
            likeness,
            closeness,
            ..
        } = &cursor
            && !(likeness.is_finite() && closeness.is_finite())
        {
            return Err(Error::Invalid);
        }
        Ok(cursor)
    }
}

/// A visible item with the facts a metadata view adds beyond [`ItemView`].
#[derive(Clone, Debug)]
pub struct VaultItem {
    /// The viewer's projection.
    pub view: ItemView,
    /// Immutable creator.
    pub creator_id: macro_user_id::user_id::MacroUserIdStr<'static>,
    /// Human grants (people and the team), loaded with the record; agent
    /// grants are never sharing. Show them only to a viewer who may manage
    /// the item (`view.can_manage`).
    pub grants: Vec<Grant>,
}

/// One page of visible items.
#[derive(Clone, Debug)]
pub struct ItemPage {
    /// Items in the query's order.
    pub items: Vec<VaultItem>,
    /// Where the next page starts; absent on the last page.
    pub next_cursor: Option<ItemCursor>,
}

/// What the repository reads for one page.
#[derive(Clone, Debug)]
pub struct PageQuery {
    /// Normalized search; empty for name order.
    pub search: String,
    /// `metadata.kind` values to keep; empty keeps all.
    pub kinds: Vec<ItemKind>,
    /// Folder ids to keep (a folder and its subtree); `None` keeps all.
    pub folders: Option<Vec<Uuid>>,
    /// Only the viewer's favorites.
    pub favorites_only: bool,
    /// Only items the viewer created, unless the viewer administers the team.
    pub managed_only: bool,
    /// Rows to read; the service asks for one more than a page to see whether another follows.
    pub limit: u16,
    /// Resume after this position.
    pub cursor: Option<ItemCursor>,
}

/// A row with its own position, so a page can end on it.
#[derive(Clone)]
pub struct RankedRecord {
    /// Stored metadata and authorization facts.
    pub record: Record,
    /// The row's position in the query's order.
    pub position: ItemCursor,
}

/// Folders a deletion removed and items it unfiled.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderDeletion {
    /// The folder and every folder under it.
    pub folders: Vec<Uuid>,
    /// Items that were filed in one of them.
    pub items: Vec<ItemId>,
}
