//! Read-only Autodesk Fusion inventory for the reviewed importer in
//! `crates/import`: the hubs, projects and folders a user's connected
//! Autodesk account sees, each file's latest version, and that version's
//! bytes, read through Autodesk Platform Services (APS) Data Management v2.
#![deny(missing_docs)]

/// The tree, its files, the errors and the read ports.
pub mod domain;
/// The APS reads through a user's connected Autodesk account, and the
/// credential-free fetch of the signed download URLs they return.
pub mod outbound;
