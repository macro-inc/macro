//! The hot tier's byte budget is only as good as its estimate of what a
//! decoded record holds: this compares the estimate with the bytes decoding
//! a record actually leaves allocated.
use cache_core::codec::{decode_record, encode_record};
use cache_core::engine::record_weight;
use cache_core::value::{CacheNumber, CacheValue, EntityKey, Record};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::BTreeMap;

/// Counts the bytes this thread holds, rounded as the estimate rounds them,
/// so tests running on other threads don't disturb it.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
}

fn rounded(layout: Layout) -> isize {
    isize::try_from(layout.size().next_multiple_of(16)).unwrap_or(isize::MAX)
}

fn count(bytes: isize) {
    // A thread's counter is gone while its locals are being destroyed.
    let _ = HELD.try_with(|held| held.set(held.get() + bytes));
}

// SAFETY: every call is passed straight to the system allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(rounded(layout));
        // SAFETY: the caller's layout, unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        count(-rounded(layout));
        // SAFETY: the caller's pointer and layout, unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = Layout::from_size_align(new_size, layout.align()).unwrap_or(layout);
        count(rounded(new_layout) - rounded(layout));
        // SAFETY: the caller's arguments, unchanged.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Bytes `make` leaves allocated in what it returns.
fn held_by<T>(make: impl FnOnce() -> T) -> (T, usize) {
    let before = HELD.with(Cell::get);
    let value = make();
    let after = HELD.with(Cell::get);
    (value, usize::try_from(after - before).unwrap_or(0))
}

fn string(text: &str) -> CacheValue {
    CacheValue::String(text.to_owned())
}

/// A message-like record: scalars, an embedded object and a list of links.
fn message(n: usize) -> Record {
    let mut fields = BTreeMap::new();
    fields.insert("__typename".to_owned(), string("ChannelMessage"));
    fields.insert("id".to_owned(), string(&format!("message-{n:08}")));
    fields.insert(
        "content".to_owned(),
        string(&"a message that says something ".repeat(1 + n % 7)),
    );
    fields.insert("createdAt".to_owned(), string("2026-12-08T12:00:00.000Z"));
    fields.insert(
        "sender".to_owned(),
        CacheValue::Ref(EntityKey::entity("User", &["sender@example.com"])),
    );
    fields.insert("edited".to_owned(), CacheValue::Bool(n.is_multiple_of(2)));
    fields.insert(
        "replyCount".to_owned(),
        CacheValue::Number(CacheNumber::PosInt(n as u64)),
    );
    fields.insert(
        "reactions".to_owned(),
        CacheValue::List(
            (0..n % 5)
                .map(|r| {
                    let mut reaction = BTreeMap::new();
                    reaction.insert("__typename".to_owned(), string("Reaction"));
                    reaction.insert("emoji".to_owned(), string(":+1:"));
                    reaction.insert(
                        "users".to_owned(),
                        CacheValue::List(vec![CacheValue::Ref(EntityKey::entity(
                            "User",
                            &[&format!("user-{r}@example.com")],
                        ))]),
                    );
                    CacheValue::Object(reaction)
                })
                .collect(),
        ),
    );
    fields.insert(
        "attachments".to_owned(),
        CacheValue::Opaque(r#"[{"name":"file.pdf","size":1024}]"#.to_owned()),
    );
    Record { fields }
}

/// A channel-like record with many member links.
fn channel(members: usize) -> Record {
    let mut fields = BTreeMap::new();
    fields.insert("__typename".to_owned(), string("Channel"));
    fields.insert("id".to_owned(), string("channel-1"));
    fields.insert("name".to_owned(), string("general"));
    fields.insert(
        "members".to_owned(),
        CacheValue::List(
            (0..members)
                .map(|n| {
                    CacheValue::Ref(EntityKey::entity(
                        "User",
                        &[&format!("member-{n}@example.com")],
                    ))
                })
                .collect(),
        ),
    );
    for n in 0..40 {
        fields.insert(format!("setting{n}"), CacheValue::Bool(n % 3 == 0));
    }
    Record { fields }
}

/// The estimate for a decoded record, less the tier entry and key it adds,
/// within a tenth of what decoding it holds.
fn assert_estimate_close(record: &Record) {
    let bytes = encode_record(record);
    // The first decode on a thread grows its inflate buffer, which it keeps.
    drop(decode_record(&bytes).unwrap());
    let (decoded, held) = held_by(|| decode_record(&bytes).unwrap());
    let key = EntityKey::entity("T", &["t"]);
    let entry = record_weight(&key, &Record::default());
    let estimate = record_weight(&key, &decoded) - entry;
    let ratio = estimate as f64 / held as f64;
    assert!(
        (0.9..=1.1).contains(&ratio),
        "estimated {estimate} bytes for a record holding {held}"
    );
}

#[test]
fn the_weight_of_a_decoded_record_is_close_to_what_it_holds() {
    for n in 0..20 {
        assert_estimate_close(&message(n));
    }
    for members in [0, 10, 500] {
        assert_estimate_close(&channel(members));
    }
}
