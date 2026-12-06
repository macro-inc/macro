//! The site over HTTP: its routes, and the headers every response carries.

mod axum_router;
pub mod security;

pub use axum_router::{SiteState, site_router};
