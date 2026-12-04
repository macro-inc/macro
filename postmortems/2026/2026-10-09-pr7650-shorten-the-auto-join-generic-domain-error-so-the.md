---
pr: 7650
title: "fix(teams): shorten the auto-join generic domain error so the toast fits"
date: 2026-10-09
area: "teams"
crates:
  - "teams"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-auth/client.ts"
  - "crates/teams/src/domain/model.rs"
  - "crates/teams/src/inbound/axum_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(teams): shorten the auto-join generic domain error so the toast fits

[#7650](https://github.com/macro-inc/macro/pull/7650), merged 2026-10-09.

## Symptom

Toggling **Auto-join on domain** on a team whose owner uses a generic email provider (e.g. gmail.com) showed the backend's 400 message verbatim in the toast:

> The domain gmail.com is a generic email domain and cannot be used for auto-join

That's 79 characters. The toast title is a single truncated line in a fixed-width card, so most of it was cut off and could not be expanded.

## Root cause

_not recorded_

## Fix

- The `ToggleAutoJoinDomainError::GenericDomainNotAllowed` message is now `Auto-join isn't available for {domain}`. The frontend still toasts it verbatim.
- The frontend fallback (used when the 400 body has no message) now matches: `Auto-join isn't available for this domain`.
- The router test now asserts the exact response body instead of only checking that it contains the domain.

About 49 characters fit in the desktop toast title. The longest domain on the generic list (`protonmail.com`, `googlemail.com`, etc.) makes the message 44 characters, so every case fits.

## How it was found

_not recorded_

## Prevention

- `cargo test -p teams`: 232 passed, including `toggle_auto_join_domain_generic_domain_response_is_bad_request` with the exact body.
- `just check`: passes.
- Local stack, in the browser: signed in as `user@example.com`, created a team, and toggled Auto-join on domain in Settings > Team. The toast reads "Auto-join isn't available for gmail.com" on one line, and the toggle stays off.

[Auto-join error toast, close-up](https://cursor.com/agents/bc-45038953-ef20-4a3b-ae89-5ec4bed9e8ad/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fauto-join-toast-closeup.png)

[Team settings with the auto-join error toast](https://cursor.com/agents/bc-45038953-ef20-4a3b-ae89-5ec4bed9e8ad/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fauto-join-toast.png)

[auto-join-generic-domain-toast.mp4](https://cursor.com/agents/bc-45038953-ef20-4a3b-ae89-5ec4bed9e8ad/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fauto-join-generic-domain-toast.mp4)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-45038953-ef20-4a3b-ae89-5ec4bed9e8ad?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-45038953-ef20-4a3b-ae89-5ec4bed9e8ad&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
