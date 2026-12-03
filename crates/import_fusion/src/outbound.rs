//! APS reads through a user's connected Autodesk account (Macro Connect's
//! `autodesk` app) and the signed-URL fetch.

/// The APS Data Management client over a connected app's API.
pub mod client;
/// The credential-free fetch of the signed download URLs OSS returns.
pub mod signed;
