---
pr: 13071
title: "fix(desktop): keep Home's last feed when its refresh fails offline"
date: 2026-12-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/work-feed/home-work-feed.test.ts"
  - "apps/web/src/features/home/work-feed/home-work-feed.ts"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/fixtures/bootstrap.ts"
  - "apps/web/tests/native/runner.ts"
severity: user-facing
source: enriched
---

# fix(desktop): keep Home's last feed when its refresh fails offline

[#13071](https://github.com/macro-inc/macro/pull/13071), merged 2026-12-02.

## Symptom

Going offline could replace Home's previously loaded empty feed and tutorial with a full load error.

## Root cause

`useWorkFeedHomeDataSource` treated an empty row list as evidence that nothing had loaded, even after a successful empty page.

## Fix

`home-work-feed.ts` distinguishes initial failure from refresh failure by whether a page loaded. It keeps the last feed and shows the existing refresh warning and retry action.

## How it was found

An offline native reproduction and the new unit case both showed the full load error replacing the empty feed.

## Prevention

`apps/web/src/features/home/work-feed/home-work-feed.test.ts` covers failed refresh after an empty successful page.

## Prior art

None found.
