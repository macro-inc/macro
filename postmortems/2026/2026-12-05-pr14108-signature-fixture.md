---
pr: 14108
title: "fix(email): verify Gmail import in the signature preview"
date: 2026-12-05
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/browser-test/signatures/signature.browser.e2e.ts"
  - "apps/web/src/features/settings/browser-test/signatures/vite.config.ts"
severity: ci
source: written
---

# fix(email): verify Gmail import in the signature preview

[#14108](https://github.com/macro-inc/macro/pull/14108), opened 2026-12-05.

## Symptom

The signature import test timed out waiting for a status message. The rich text conversion test intermittently lost the editor after clicking Continue.

## Root cause

The status element in the fixture renders the latest toast. The import flow stopped emitting a success toast because the signature preview already shows the result. Separately, Vite skipped dependency pre-bundling when its scan could not resolve the sandboxed-frame virtual module. When consent loaded Quill, Vite could re-optimize dependencies and reload the page, resetting the selected tab.

## Fix

Start from an empty signature and check that Gmail import adds the original nested HTML to the preview and saves it. Wait for the rich text editor to appear before exercising the switch back to imported HTML. Register the app's sandboxed-frame plugin in the fixture and pre-bundle Quill at startup.

## How it was found

The main workflow logs showed the empty toast region and a missing editor after consent. A local cold-cache run failed all four import attempts and two of four conversion attempts. Vite logged a dependency scan failure followed by a reload after discovering Quill. [Main run](https://github.com/macro-inc/macro/actions/runs/47467574786), [later run](https://github.com/macro-inc/macro/actions/runs/47467795221).

## Prevention

The fixture asserts the imported HTML in the preview and its saved value. The optimizer configuration makes the dependency used by the conversion path available before the first interaction.

## Prior art

- Removal of the redundant import notification. [#13575](https://github.com/macro-inc/macro/pull/13575)
- HTML preservation and conversion consent in the signature browser fixture. [#8872](https://github.com/macro-inc/macro/pull/8872)
- The virtual module and its Vite plugin. [#11785](https://github.com/macro-inc/macro/pull/11785)
