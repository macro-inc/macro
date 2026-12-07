//! The testkit's service suites ([`connector_testkit::suites`]) through the
//! HTTP edge: every case drives `connector_inbound`'s routers over the core
//! by way of [`connector_e2e::OverHttp`], so the same cases that prove the
//! core in process prove the edge and the core together.

connector_testkit::service_suites!(connector_e2e::OverHttp);
