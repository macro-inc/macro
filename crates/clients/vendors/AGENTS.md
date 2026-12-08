# crates/clients/vendors

Vendor SDK clients: Anthropic, FusionAuth, Gmail, Loops, OpenBao, OpenSearch
(client and query builder), the Stripe SDK type bindings, the analytics client,
and the `macro_redis` wrapper. Domain crates implement their ports over these;
a client crate holds no domain logic.

Third-party hosts with a test double are typed in `crates/platform/config/service_urls`
(see `.agents/rules/config-and-service-urls.md`). Group notes and the crate
table: [`../README.md`](../README.md).
