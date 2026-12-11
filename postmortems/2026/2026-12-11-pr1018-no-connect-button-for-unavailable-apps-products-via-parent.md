---
pr: 1018
title: "fix(agent-egress): no connect button for unavailable apps; products count as connected through their parent"
date: 2026-12-11
area: "agent-egress"
crates:
  - "agent_egress_core"
  - "agent_egress_outbound"
  - "integrations_core"
  - "agent_harness_outbound"
paths:
  - "crates/ai/teammates/agent_egress/core/src/model.rs"
  - "crates/ai/teammates/agent_egress/core/src/service.rs"
  - "crates/ai/teammates/agent_egress/core/src/service/actor.rs"
  - "crates/ai/teammates/agent_egress/outbound/src/mcp_credentials.rs"
  - "crates/integrations/integrations/core/src/models.rs"
  - "crates/integrations/integrations/core/src/resolve.rs"
  - "crates/ai/sessions/agent_harness/outbound/src/connected_apps.rs"
  - "postmortems/2026/2026-12-11-pr1018-no-connect-button-for-unavailable-apps-products-via-parent.md"
severity: user-facing
source: written
---

# fix(agent-egress): no connect button for unavailable apps; products count as connected through their parent

[#1018](https://github.com/macro-inc/macro-internal/pull/1018).

## Symptom

An agent teammate pinned to an app no catalog row serves replied with a connect button for it, and clicking the button showed "Failed to connect". Separately, after a person connected a product app (an endpoint that is part of another integration) from an agent's connect button, the session waiting on it did not continue.

## Root cause

`not_connected_text` built the `m-connect-app` chip from the agent's pinned slug for any app the owner had no usable connection to, without asking the catalog whether a new connection could be made. `place()` then refused the connect with `UnknownApp`. For products, `place()` connects the parent's source app, so the stored connection identifies only as the parent. `McpConnections::status(App(product))` found no entry and answered `NotConnected`, which the wake check (`ConnectorsConnectedApps`) read as not connected.

## Fix

The egress credentials adapter asks `ConnectionManagementService::connectable` before answering with a connect prompt. When the app cannot be connected it resolves as the new `McpResolution::Unavailable`, which the proxy answers with fixed text saying the app is not available in Macro right now, with no chip. The resolver now records, for each product with no connection of its own, the parent whose counted connection is at the product's source. `McpConnections::status` and the new `connected_name` answer for the product from that parent.

## How it was found

Code reading along the agent connect flow, confirmed by unit tests that failed before the fix.

## Prevention

Unit tests in egress core and outbound for the unavailable answer (direct and acting-as paths), a resolver test for a product standing with its parent's connection (and not another source's), and a connected-apps test for a product.

## Prior art

None found.
