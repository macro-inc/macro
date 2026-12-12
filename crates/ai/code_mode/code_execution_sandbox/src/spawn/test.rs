use super::*;

#[test]
fn slots_are_unique_and_come_back() {
    let slots = UidSlots::new(SLOT_BASE, 2);
    let first = slots.take().expect("a slot");
    let second = slots.take().expect("a slot");
    assert_eq!((first.uid(), second.uid()), (SLOT_BASE, SLOT_BASE + 1));
    assert!(slots.take().is_none(), "all taken");
    drop(first);
    let again = slots.take().expect("the freed slot");
    assert_eq!(again.uid(), SLOT_BASE);
    assert_eq!(slots.available(), 0);
    drop((again, second));
    assert_eq!(slots.available(), 2);
}
