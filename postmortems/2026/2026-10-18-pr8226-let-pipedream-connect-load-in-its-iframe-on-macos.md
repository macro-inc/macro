---
pr: 8226
title: "fix(desktop): let Pipedream Connect load in its iframe on macOS"
date: 2026-10-18
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/core/pipedream/connect-ui.ts"
  - "apps/web/tauri/navigation_plugin/src/lib.rs"
  - "apps/web/tauri/navigation_plugin/src/tests.rs"
  - "apps/web/tauri/src-tauri/src/lib.rs"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
severity: user-facing
source: backfilled
---

# fix(desktop): let Pipedream Connect load in its iframe on macOS

[#8226](https://github.com/macro-inc/macro/pull/8226), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Bug #11: on macOS desktop, clicking Connect on an agent tool (Agents → Connections) froze the app until it was relaunched. The only desktop user who tried, Antoine, hit it on all 4 attempts on Oct 15. PostHog showed a cold start 40 s to 14 min after each click, with no JS error. No Pipedream webhook arrived for him during that window. The same connects worked on web.

The cause is the desktop navigation plugin:

- wry 0.57 on macOS calls the navigation handler for every `decidePolicyForNavigationAction`, including iframe loads. Neither wry nor our tauri fork filters by frame.
- `MacroNavigationPlugin` therefore saw Pipedream's Connect page (`https://pipedream.com/_static/connect.html`), which `connect-ui.ts` loads in a full-screen iframe. The page is not an allowlisted origin, so the plugin classified it as external: it cancelled the frame and opened the page in the system browser.
- That left an empty full-screen iframe at `z-index: 2147483647` over the app, swallowing every click with no way to close it. Relaunching was the only way out, which is the "restart" in the report.

## Fix

```
iframe src = pipedream.com/_static/connect.html
  on_navigation ── before: External → open in browser, cancel frame  (blank overlay)
                └─ after:  Embedded → load in place
  window.open(same URL) → still External (system browser)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tauri/navigation_plugin/src/tests.rs`

## Prior art

_not recorded_
