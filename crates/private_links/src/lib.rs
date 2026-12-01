#![deny(missing_docs)]
//! Private links: shareable links to Macro items that open only for people
//! who already have access through Macro's own permissions, never through a
//! public link, and that reveal nothing about the item to anyone else.
pub mod domain;
pub mod inbound;
pub mod outbound;
