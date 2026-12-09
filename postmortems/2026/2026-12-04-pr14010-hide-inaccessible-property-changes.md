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
  - "crates/search/feeds/activity/AGENTS.md"
  - "crates/search/feeds/activity/Cargo.toml"
  - "crates/search/feeds/activity/core/src/activity_range/test.rs"
  - "crates/search/feeds/activity/core/src/mod.rs"
  - "crates/search/feeds/activity/core/src/ports.rs"
  - "crates/search/feeds/activity/core/src/property_visibility.rs"
  - "crates/search/feeds/activity/core/src/service/test.rs"
  - "crates/search/feeds/activity/core/src/visible_reads.rs"
  - "crates/search/feeds/activity/core/src/visible_reads/test.rs"
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo.rs"
  - "crates/search/feeds/activity/outbound/src/pg_activity_repo/test.rs"
  - "crates/ai/sessions/agent_session/AGENTS.md"
  - "crates/ai/sessions/agent_session/core/src/activity.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/activity.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/tool_actions.rs"
  - "crates/ai/primitives/agent_tools/src/tool_context.rs"
  - "crates/ai/primitives/agent_tools/src/tool_context/initiatives.rs"
  - "crates/graphql/complete_graph/AGENTS.md"
  - "crates/graphql/complete_graph/src/schema.rs"
  - "crates/graphql/complete_graph/src/schema/test.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_member_access.rs"
  - "crates/graphql/graphql_activity/AGENTS.md"
  - "crates/graphql/graphql_activity/Cargo.toml"
  - "crates/graphql/graphql_activity/src/loaders.rs"
  - "crates/graphql/graphql_activity/src/subscriptions.rs"
  - "crates/graphql/graphql_activity/src/subscriptions/test.rs"
  - "crates/projects/project/AGENTS.md"
  - "crates/projects/project/Cargo.toml"
  - "crates/projects/project/core/src/history.rs"
  - "crates/projects/project/inbound/src/axum_router/test.rs"
  - "crates/projects/project/outbound/src/pg_initiative_repo/test/history.rs"
  - "crates/projects/project/outbound/src/pg_initiative_repo/test/toolset.rs"
  - "crates/databases/properties/AGENTS.md"
  - "crates/databases/properties/Cargo.toml"
  - "crates/databases/properties/core/src/service_impl.rs"
  - "crates/databases/properties/core/src/service_impl/activity_visibility.rs"
  - "crates/databases/properties/inbound/src/axum_router/test/crm_contact_access.rs"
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
