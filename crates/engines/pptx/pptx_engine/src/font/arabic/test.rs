use super::*;

#[test]
fn joining_types() {
    assert_eq!(joining('\u{0628}'), Joining::Dual, "beh");
    assert_eq!(joining('\u{0627}'), Joining::Right, "alef");
    assert_eq!(joining('\u{064E}'), Joining::Transparent, "fatha");
    assert_eq!(joining('\u{0640}'), Joining::Causing, "tatweel");
    assert_eq!(joining('a'), Joining::None);
}
