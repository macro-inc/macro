use super::{LevelsVerdict, levels_verdict};
use crate::domain::models::AccessLevel;

#[test]
fn no_level_is_no_access() {
    assert_eq!(levels_verdict(None, None), LevelsVerdict::NoAccess);
    assert_eq!(
        levels_verdict(None, Some(AccessLevel::View)),
        LevelsVerdict::NoAccess
    );
}

#[test]
fn any_level_without_a_public_link_is_beyond_it() {
    assert_eq!(
        levels_verdict(Some(AccessLevel::View), None),
        LevelsVerdict::BeyondPublicLink
    );
}

#[test]
fn a_level_above_the_public_link_comes_from_elsewhere() {
    assert_eq!(
        levels_verdict(Some(AccessLevel::Edit), Some(AccessLevel::View)),
        LevelsVerdict::BeyondPublicLink
    );
    assert_eq!(
        levels_verdict(Some(AccessLevel::Owner), Some(AccessLevel::Edit)),
        LevelsVerdict::BeyondPublicLink
    );
}

#[test]
fn a_level_the_public_link_gives_needs_a_grant() {
    assert_eq!(
        levels_verdict(Some(AccessLevel::View), Some(AccessLevel::View)),
        LevelsVerdict::NeedsGrant
    );
    assert_eq!(
        levels_verdict(Some(AccessLevel::Comment), Some(AccessLevel::Comment)),
        LevelsVerdict::NeedsGrant
    );
}
