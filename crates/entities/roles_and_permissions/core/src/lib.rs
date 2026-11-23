#![deny(missing_docs)]
//! This crate contains the domain for handling roles and permissions for users.

pub mod model;

#[cfg(feature = "ports")]
pub mod port;

#[cfg(feature = "ports")]
pub mod service;
