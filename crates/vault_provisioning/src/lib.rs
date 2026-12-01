//! Create-only provisioning of Passwords team vaults in OpenBao: the domain
//! state machine, its ports, the internal HTTP routes, and the OpenBao
//! adapter. The service binary is `services/openbao_provisioner`.
pub mod domain;
pub mod inbound;
pub mod outbound;
