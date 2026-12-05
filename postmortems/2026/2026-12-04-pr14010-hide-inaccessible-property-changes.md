---
pr: 14010
title: "fix(activity): hide inaccessible property changes"
date: 2026-12-04
area: "activity"
crates:
  - "activity"
  - "properties"
  - "graphql_activity"
  - "agent_session"
  - "initiative"
  - "complete_graph"
  - "ai_tools"
  - "document_storage_service"
  - "agent_harness_service"
paths:
  - "Cargo.lock"
  - "apps/docs/concepts/properties.mdx"
  - "crates/activity/AGENTS.md"
  - "crates/activity/Cargo.toml"
  - "crates/activity/src/domain/activity_range/test.rs"
  - "crates/activity/src/domain/mod.rs"
  - "crates/activity/src/domain/ports.rs"
  - "crates/activity/src/domain/property_visibility.rs"
  - "crates/activity/src/domain/service/test.rs"
  - "crates/activity/src/domain/visible_reads.rs"
  - "crates/activity/src/domain/visible_reads/test.rs"
  - "crates/activity/src/outbound/pg_activity_repo.rs"
  - "crates/activity/src/outbound/pg_activity_repo/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/activity.rs"
  - "crates/agent_session/src/inbound/axum_router/activity.rs"
  - "crates/agent_session/src/inbound/axum_router/test/tool_actions.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/ai_tools/src/tool_context/initiatives.rs"
  - "crates/complete_graph/AGENTS.md"
  - "crates/complete_graph/src/schema.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/complete_graph/src/schema/test/crm_member_access.rs"
  - "crates/graphql_activity/AGENTS.md"
  - "crates/graphql_activity/Cargo.toml"
  - "crates/graphql_activity/src/loaders.rs"
  - "crates/graphql_activity/src/subscriptions.rs"
  - "crates/graphql_activity/src/subscriptions/test.rs"
  - "crates/initiative/AGENTS.md"
  - "crates/initiative/Cargo.toml"
  - "crates/initiative/src/domain/history.rs"
  - "crates/initiative/src/inbound/axum_router/test.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/test/history.rs"
  - "crates/initiative/src/outbound/pg_initiative_repo/test/toolset.rs"
  - "crates/properties/AGENTS.md"
  - "crates/properties/Cargo.toml"
  - "crates/properties/src/domain/service_impl.rs"
  - "crates/properties/src/domain/service_impl/activity_visibility.rs"
  - "crates/properties/src/inbound/axum_router/test/crm_contact_access.rs"
  - "docs/agent-guide/activity.md"
  - "docs/architecture/agent-activity-correlation.md"
  - "postmortems/2026/2026-12-04-pr14010-hide-inaccessible-property-changes.md"
  - "services/agent_harness_service/src/lib.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: written
---

# fix(activity): hide inaccessible property changes

## Symptom

Activity on a shared record exposed another user's personal property values,
including previous values and raw select-option identifiers.

## Root cause

PropertyChanged events retain their old and new values. History readers and
subscriptions checked record access without checking access to the property's
definition, so fixing current property reads alone did not protect history.

## Fix

Apply the properties domain's current definition policy before returning an
entire property-change event. Feed, per-entity, project and session readers and
subscriptions use primary-backed definition access. Deleted and malformed
property changes fail closed; raw pagination cursors remain unchanged.

## How it was found

An app walkthrough reproduced personal text in shared record Activity. Tracing
history readers and subscription serialization identified the missing check.

## Prevention

The owner-positive personal-property history regression failed before the fix:
a teammate received two changes instead of the single readable team change.
Tests also cover entity edges, agent ranges, session history, queued events,
malformed history and the real property-definition visibility adapter.

## Prior art

- #13795: CRM Team Activity requires current record visibility; definition access
  is a separate capability on the same record.
- #10839: retained activity and subscriptions recheck permissions after revocation.
- #6837: access to an action's parent does not grant access to referenced objects.
- #13036: activity cleanup announcements preserve recipient privacy.
