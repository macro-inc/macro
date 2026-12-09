---
pr: 363
title: "fix(calendar): hide noreply subdomains from people suggestions"
date: 2026-12-09
area: "calendar"
crates:
  - "web"
  - "subsequence_match"
  - "cache-core"
  - "email_core"
paths:
  - "apps/web/src/lib/core/user/automated-address.test.ts"
  - "apps/web/src/lib/core/user/automated-address.ts"
  - "crates/email/email/core/src/service/user.rs"
  - "crates/email/email/core/src/service/user/test.rs"
  - "crates/local_cache/cache_core/src/people/name_search/reader.rs"
  - "crates/local_cache/cache_core/src/people/name_search/reader/test.rs"
  - "crates/types/primitives/subsequence_match/AGENTS.md"
  - "crates/types/primitives/subsequence_match/src/ranking.rs"
  - "crates/types/primitives/subsequence_match/src/ranking/automated-recipient-fixtures.tsv"
  - "crates/types/primitives/subsequence_match/src/ranking/test.rs"
  - "postmortems/2026/2026-12-09-pr363-hide-noreply-subdomains-from-people-suggestions.md"
severity: user-facing
source: written
---

# fix(calendar): hide noreply subdomains from people suggestions

[#363](https://github.com/macro-inc/macro-internal/pull/363).

## Symptom

Calendar guest pickers kept suggesting notification senders whose automated marker sits in the domain rather than the local part (a noreply subdomain): on an empty browse and for a partial query such as "noreply", on desktop and phone, in event create and edit, invite guests, forward invitation and calendar drafts. The email composer and the server-side recipient scores used the same rule.

## Root cause

`isAutomatedAddress` (web) and `is_automated_recipient_local_part` (Rust, used by the cache people search and the email recipient scores) read only the local part, so an ordinary-looking local part on a noreply subdomain passed both.

## Fix

`is_automated_recipient(local, domain)` and `isAutomatedAddress` hold every subdomain label to the local-part rule, skipping the last two labels so a company named like a marker keeps its people. Both Rust callers pass the parsed domain. The shared fixture now lists whole addresses, so the web and Rust rules stay in agreement on domains too.

## How it was found

A dev walk of #238 on a test account: five notification senders on a noreply subdomain stayed in every guest picker after #238 shipped.

## Prevention

`automated-recipient-fixtures.tsv` covers subdomain cases on both sides of the line, including the two-part public suffix limit, and is read by both the TypeScript and Rust tests. The cache reader test and the recipient score test each gained a noreply-subdomain row, and the crate's `AGENTS.md` records the rule.

## Prior art

- [#238](https://github.com/macro-inc/macro-internal/pull/238) `postmortems/2026/2026-12-09-pr238-hide-automated-addresses-in-guest-suggestions.md`: routed calendar guest pickers through `isSuggestedAddress`, but the predicate still read only the local part.
- [#250](https://github.com/macro-inc/macro-internal/pull/250) `postmortems/2026/2026-12-08-pr250-rank-composer-recipients-by-frecency-and-local-part.md`: added the Rust rule to the recipient scores and the parity fixture; a rule change must reach both languages through that fixture.
- [#8799](https://github.com/macro-inc/macro/pull/8799) `postmortems/2026/2026-10-30-pr8799-commit-the-typed-recipient-and-hide-automated.md`: the original composer suppression, by local part only.
