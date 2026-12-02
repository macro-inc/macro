//! HTTP adapters: the `/artifacts` API and the content domain.

pub mod axum_router;
pub mod content_router;
#[cfg(feature = "consumer")]
pub mod database_events;
pub mod gallery_router;
#[cfg(feature = "consumer")]
pub mod preview_renderer;
pub mod preview_router;
pub mod refresh_router;
pub mod runtime_router;
pub mod shared_reads_router;
