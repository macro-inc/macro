---
vendor: asana
apps: [asana]
state: needs-human
portal: https://app.asana.com/0/my-apps
account: connect@macro.com (Asana user, not yet in an organization)
submitted:
last_contact:
next_action: Decide whether connect@macro.com may join Macro's existing macro.com Asana organization (Asana puts every macro.com address there, possibly a seat on Macro's plan); then register Connect's app in the developer console, Pulumi ownAppCredentials, conformance, live
next_action_owner: human
due: 2026-11-09
---

## Requirements

`mcp.asana.com/v2/mcp` has no DCR or CIMD. Self-serve app in the Asana developer console.

## Scopes

## Log

- 2026-10-30: Record created from [the research](../docs/research/vendor-auth.csv).
- 2026-11-03: Pending catalog entry added (`crates/connect_registry/apps/asana`), so Macro's directory lists it once live. Whether Macro has its own app does not matter: Connect needs an app registered to Connect's callback, so the human question is dropped.
- 2026-11-03: Signed up at app.asana.com with Google as connect@macro.com. Asana then requires joining the existing "macro.com" organization (all macro.com addresses belong to it; "This doesn't look like my company" only points to support at asana.com). Stopped there: joining adds a member, maybe a paid seat, to Macro's own Asana. Human queue.
