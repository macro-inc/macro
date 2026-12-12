use super::*;

mod contact_listing;
mod exclusions;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}
