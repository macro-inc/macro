---
pr: 520
title: "fix(crm): hide the saved status while sharing stops and name rules without a kind"
date: 2026-12-10
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/core/email-policy.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.test.ts"
  - "apps/web/src/features/crm/primitives/email-policy-settings.ts"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr520-hide-the-saved-status-while-sharing-stops-and-name-rules-without-a-kind.md"
severity: user-facing
source: written
---

# fix(crm): hide the saved status while sharing stops and name rules without a kind

[#520](https://github.com/macro-inc/macro-internal/pull/520).

## Symptom

In Settings → CRM, pressing Stop sharing after saving sharing rules left
"Rules saved. Matching email is now shared." and the rule warnings on screen
next to "Stopping sharing…". A rule without a `kind` failed Save and Preview
with the server's parser text ("invalid email rules: include[0]: missing field
`kind` at line 1 column 74").

## Root cause

The stop flow (`beginStop`/`endStop`) is a separate write path from the
editor's `beginEdit`/`save`. Only the editor path resets the editor's notices,
so the stop path left them showing. The only client check before a rule
request was the JSON parse. Any other malformed rule reached the server, and
the editor displayed the server's serde error text as is.

## Fix

`EmailPolicyNotices` hides the editor's notices while `state.stopping` is set.
`endStop(true)` clears them, rule warnings included. They are hidden rather
than cleared at stop start, because a stop can fail. Clearing `saved` then
would re-enable Save for rules that are already active, and that Save would
write a duplicate revision. `firstRuleWithoutKind` refuses an included rule
without a string `kind` on Save and on Preview, before any request, with
"Rule N needs a kind field.".

## How it was found

Found while verifying the rule-format and Stop-sharing changes on dev, on
desktop and phone.

## Prevention

`email-policy-settings.test.ts` covers both behaviours, and both cases fail
without the fix:
- Saved state survives a failed stop and is cleared by a successful one.
- The rule without a kind is refused on Save and on Preview without calling
  the API.

`crm-email-privacy.spec.ts` checks that "Rules saved" disappears while
stopping and returns when the stop fails.

## Prior art

- [#13525](https://github.com/macro-inc/macro/pull/13525): fixed a false
  "Sharing changed" warning after Stop and added the `writing` flag. The
  lesson: stop is its own write path, so every editor notice has to be handled
  there too.
- [#14949](https://github.com/macro-inc/macro/pull/14949)
  (`postmortems/2026/2026-12-08-pr14949-mark-current-email-sharing-option-and-group-archived-blocked-domains.md`):
  the status line is derived from the policy mode through `emailSharingMode`,
  not from the notices.
- [#11417](https://github.com/macro-inc/macro/pull/11417) added the
  client-side invalid-JSON message, and #476 added the Rule format page. This
  fix extends the same client-side check to a missing `kind`.
