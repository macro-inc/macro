---
pr: 14110
title: "fix(email): pre-bundle the compose browser fixture dependencies"
date: 2026-12-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/vite.config.ts"
severity: ci
source: written
---

# fix(email): pre-bundle the compose browser fixture dependencies

[#14110](https://github.com/macro-inc/macro/pull/14110), opened 2026-12-05.

## Symptom

The already-sent draft recovery test sometimes timed out waiting for the initial background save. The retry could pass on the same commit.

## Root cause

The compose fixture omitted the Vite plugin that resolves the sandboxed-frame virtual module. Vite skipped dependency pre-bundling when that import failed to resolve. As dependencies loaded later, Vite re-optimized them and reloaded the page, discarding the fixture's editor text and in-memory save history. Whether a test sees the reset depends on when the reload lands.

## Fix

Register the app's sandboxed-frame plugin so the fixture can pre-bundle dependencies at startup. The browser test continues to check that the already-sent response keeps the newer text in a new draft without offering recovery.

## How it was found

Two main runs logged the dependency scan failure before timing out at the first save count. On a local cold-cache run, the browser trace recorded the first save, then a reload before the report of the already-sent response. The replacement page had an empty editor and a save count of zero. A separate 50-repeat baseline passed despite startup reloads, showing that those reloads do not always overlap the test's changes. [Main run](https://github.com/macro-inc/macro/actions/runs/47467574786), [second run](https://github.com/macro-inc/macro/actions/runs/47461246686).

## Prevention

The fixture resolves the same virtual module as the web app. The cold-cache test exercises the previously intermittent state loss at its normal browser entry point.

## Prior art

- The already-sent draft recovery behavior and fixture coverage. [#11255](https://github.com/macro-inc/macro/pull/11255)
- The virtual module and its Vite plugin. [#11785](https://github.com/macro-inc/macro/pull/11785)
