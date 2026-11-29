//! Table-changed and awareness fan-out through the connection gateway; each
//! client re-runs its own queries as itself, so results are never pushed.

include!("gateway_event_publisher_body.rs");
include!("no_op_table_event_publisher.rs");

#[cfg(test)]
mod test;
