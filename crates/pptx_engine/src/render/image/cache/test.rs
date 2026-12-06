use super::*;

fn picture(bytes: usize) -> Option<Arc<Raster>> {
    Some(Arc::new(Raster {
        width: (bytes / 4) as u32,
        height: 1,
        pixels: vec![0; bytes],
    }))
}

fn key(part: &str, variant: &str) -> ImageKey {
    ImageKey {
        part: part.to_owned(),
        variant: variant.to_owned(),
    }
}

#[test]
fn the_least_recently_used_picture_leaves_past_the_budget() {
    let mut cache = ImageCache::with_budget(100);
    cache.insert(key("a", ""), picture(40));
    cache.insert(key("b", ""), picture(40));
    // Using `a` makes `b` the oldest.
    assert!(cache.get(&key("a", "")).is_some());
    cache.insert(key("c", ""), picture(40));
    assert!(cache.contains(&key("a", "")));
    assert!(!cache.contains(&key("b", "")));
    assert!(cache.contains(&key("c", "")));
    assert_eq!(cache.bytes(), 80);
}

#[test]
fn a_picture_over_the_budget_is_kept_alone() {
    let mut cache = ImageCache::with_budget(100);
    cache.insert(key("a", ""), picture(40));
    cache.insert(key("big", ""), picture(400));
    assert!(!cache.contains(&key("a", "")));
    assert!(cache.contains(&key("big", "")));
    assert_eq!(cache.bytes(), 400);
}

#[test]
fn undecodable_parts_are_remembered_and_cost_nothing() {
    let mut cache = ImageCache::with_budget(100);
    cache.insert(key("bad", ""), None);
    cache.insert(key("a", ""), picture(100));
    assert_eq!(cache.get(&key("bad", "")), Some(None));
    assert_eq!(cache.bytes(), 100);
}

#[test]
fn forgetting_a_part_drops_every_variant() {
    let mut cache = ImageCache::with_budget(1000);
    cache.insert(key("a", ""), picture(40));
    cache.insert(key("a", "bordered"), picture(48));
    cache.insert(key("b", ""), picture(40));
    cache.forget("a");
    assert!(!cache.contains(&key("a", "")));
    assert!(!cache.contains(&key("a", "bordered")));
    assert_eq!(cache.bytes(), 40);
}

#[test]
fn a_decoded_size_outlives_its_picture() {
    let mut cache = ImageCache::with_budget(100);
    cache.insert(key("a", ""), picture(80));
    // Its prepared copy pushes the decoded picture out.
    cache.insert(key("a", "true []"), picture(80));
    assert!(!cache.contains(&key("a", "")));
    assert_eq!(cache.size("a"), Some((20, 1)));
    cache.forget("a");
    assert_eq!(cache.size("a"), None);
}
