use super::*;

#[test]
fn slack_v2_folds_to_slack_and_other_slugs_stay() {
    assert_eq!(canonical_slug("slack_v2"), "slack");
    assert_eq!(canonical_slug("slack"), "slack");
    assert_eq!(canonical_slug("linear"), "linear");
}
