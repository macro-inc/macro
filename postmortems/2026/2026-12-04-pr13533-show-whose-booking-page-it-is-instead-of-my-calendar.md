---
pr: 13533
title: "fix(scheduling): show whose booking page it is instead of \"My calendar\""
date: 2026-12-04
area: "scheduling"
crates:
  - "calendar_scheduling"
  - "teams"
  - "ai_tools"
  - "apps/web"
  - "apps/docs"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-picker.tsx"
  - "apps/web/src/features/scheduling/components/public-booking-profile.tsx"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "crates/ai_tools/src/test/booking_links.rs"
  - "crates/calendar_scheduling/AGENTS.md"
  - "crates/calendar_scheduling/src/domain/availability.rs"
  - "crates/calendar_scheduling/src/domain/ports.rs"
  - "crates/calendar_scheduling/src/domain/service.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/domain/service/test/page_name.rs"
  - "crates/calendar_scheduling/src/inbound/router/test.rs"
  - "crates/calendar_scheduling/src/outbound/macro_services.rs"
  - "crates/teams/src/outbound/team_repo.rs"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: written
---

# fix(scheduling): show whose booking page it is instead of "My calendar"

[#13533](https://github.com/macro-inc/macro/pull/13533), merged YYYY-MM-DD.

## Symptom

A booking page its owner never renamed showed "My calendar" to every visitor,
as the page heading and above a link's title. It read as the visitor's own
calendar and stayed in English on pages shown in other languages.

## Root cause

`Service::settings` gave a new page the English text "My calendar" as its
name, and the first save stored it as if the owner had typed it. A stored name
is shown verbatim, so the default could neither be translated nor tell
visitors whose page it was.

## Fix

A blank name, or exactly the old default, now counts as unset and is filled at
read time with the team's name or the owner's display name, through two new
`Directory` lookups. Every client saves back the profile it read (the editor,
booking-link create and edit, the web's default-link creation), so `save`
stores a name equal to that fallback as unset, before the length check. A
failed lookup shows no name instead of failing the page. Stored rows are not
migrated.

## How it was found

Spotted on a booking page shown in another language. Review found the
read-then-save round trip and the lookup failure path.

## Prevention

`crates/calendar_scheduling/src/domain/service/test/page_name.rs` covers new
and legacy pages, typed names, a booking-link save, an owner name over the
limit, and failed lookups. The crate's `AGENTS.md` says never to store a
default name.

## Prior art

- [#12792](https://github.com/macro-inc/macro/pull/12792) `postmortems/2026/2026-12-01-pr12792-give-a-booking-link-only-once-a-calendar-is.md`: the web creates the default link by saving back the profile `settings` returned, so anything a read fills in comes back on a save.
- [#6228](https://github.com/macro-inc/macro/pull/6228) `postmortems/2026/2026-09-08-pr6228-name-a-shared-calendar-organizer-instead-of-its.md`: a fallback that returns looking like a real name must be recognized as the fallback.
