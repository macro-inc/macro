//! Domain layer: models, the message engineers read, ports and the service.

pub mod message;
pub mod models;
pub mod ports;
pub mod service;

#[cfg(test)]
mod test;
