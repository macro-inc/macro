//! The connector service's domain: models, ports and provider parts. No I/O.
//!
//! - `ports::inbound`: what drives the core (the HTTP edge, the scheduler, tests).
//! - `ports::outbound`: what the core needs (network, storage, keys, time, randomness).
//! - `provider`: the parts a provider is built from, and the catalog.
//! - `provider_def`: a provider as data.
//! - `model`: the data they exchange.
//! - `service`: `ConnectorService`, which implements every inbound port.
//! - `catalog`: `DefinitionCatalog`, which builds specs from definitions.
//! - `conventions`: the OAuth `state` shape, the issuing-client config key,
//!   the confirm landing parameter and the session tag the pipelines,
//!   catalog and MCP share.
//! - `mcp`: MCP authorization: specs for servers named by URL and for
//!   `mcp_oauth` definitions.
pub mod catalog;
pub mod conventions;
pub mod mcp;
pub mod model;
pub mod ports;
pub mod provider;
pub mod provider_def;
pub mod service;
