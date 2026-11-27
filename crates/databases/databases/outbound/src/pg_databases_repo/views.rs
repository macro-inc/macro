//! View and card-place statements over any connection.
//!
//! A card's lane is stored as text (`database_view_positions.lane`): an
//! option's lane as the option's id, the lane of empty cells as the empty
//! string, and a person's lane as `user:` and their user id. Options and
//! empty cells keep the spelling they had when only selects grouped
//! boards, so places stored then read the same; a user id never parses as
//! a uuid, and the prefix keeps it from ever being taken for one.

include!("views_body.rs");

#[cfg(test)]
mod test;
