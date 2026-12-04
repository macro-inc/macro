---
pr: 2852
title: "fix(teams): team invite email links to sign up not link acceptance page"
date: 2026-04-27
area: "teams"
crates: []
paths:
  - "js/app/packages/service-clients/service-notification/generated/schemas/inviteToTeamMetadata.ts"
  - "js/app/packages/service-clients/service-notification/generated/zod.ts"
  - "js/app/packages/service-clients/service-notification/openapi.json"
  - "rust/cloud-storage/invite_email/src/lib.rs"
  - "rust/cloud-storage/invite_email/templates/invite_to_team.html"
  - "rust/cloud-storage/notification_service/src/api/user_notification/test.rs"
  - "rust/cloud-storage/teams/src/domain/team_service.rs"
severity: user-facing
source: enriched
---

# fix(teams): team invite email links to sign up not link acceptance page

[#2852](https://github.com/macro-inc/macro/pull/2852), merged 2026-04-27.

## Symptom

Team invitation emails linked to the general signup page.

## Root cause

`InviteToTeamMetadata` used `signup_url` and did not carry the invitation ID required for a team-specific link.

## Fix

`invite_email/src/lib.rs` adds `team_invite_id` to the metadata and builds an `invite_url` for that invitation. The generic signup path still uses the shared environment-specific frontend host.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/notification_service/src/api/user_notification/test.rs` adds the new invitation ID to its fixture.

## Prior art

None found.
