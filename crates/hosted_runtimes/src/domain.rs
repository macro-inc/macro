//! Models, the lifecycle state machine, ports and services.

pub mod agent;
pub mod agent_redelivery;
#[cfg(feature = "ports")]
pub mod channel_admin;
pub mod claude_sign_in;
pub mod computer_admin;
pub mod enrollment;
#[cfg(test)]
pub(crate) mod fakes;
pub mod guest;
pub mod host_admin;
pub mod ids;
pub mod image;
pub mod image_admin;
pub mod image_upgrade;
pub mod lifecycle;
pub mod models;
pub mod moves;
#[cfg(feature = "ports")]
pub mod operator;
pub mod overcommit;
pub mod ports;
pub mod release_channel;
pub mod release_rollout;
pub mod rollout;
pub mod runtime_admin;
pub mod runtime_publish;
pub mod runtime_release;
pub mod runtime_update;
pub mod service;
pub mod setup;
pub mod spec;
pub mod usage;

/// Trace propagation and lifecycle measurements.
pub mod telemetry;
