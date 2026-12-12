---
pr: 1269
title: "fix(search): keep a long address or link a search instead of opening the composer"
date: 2026-12-12
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/core/universal-input-mode.test.ts"
  - "apps/web/src/features/command/core/universal-input-mode.ts"
  - "apps/web/src/features/command/core/unspaced-script.ts"
  - "apps/web/src/features/command/mobile/mobileSearchState.test.ts"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "postmortems/2026/2026-12-12-pr1269-keep-a-long-address-or-link-a-search-instead-of-opening-the-composer.md"
severity: user-facing
source: written
---

# fix(search): keep a long address or link a search instead of opening the composer

[#1269](https://github.com/macro-inc/macro-internal/pull/1269), opened 2026-12-12.

## Symptom

On a phone, typing an email address of 34 characters or more into Search opened a new message in the composer instead of showing results, and offered no full-text search. Cmd+K did the same. A shorter address showed results, and the Search page always does.

## Root cause

`shouldUseUniversalInputForSearch` (`features/command/core/universal-input-mode.ts`) turns a search into the composer once its text, search operators left out, reaches 34 characters, so that a typed request becomes a draft. It counted a single word like any other text, so a long address, link or id crossed the line. The composer then guessed an intent (Message, for an address), and the phone hides results, category pills and full-text search while the composer is open. An `OR` joining two operators also counted as a word, because operator spans leave a joining `OR` out on purpose. As a result, a search the phone's Type, From or Tag buttons had written as `type:task OR type:doc` still opened the composer when followed by a long address.

## Fix

Text with no whitespace outside its operators stays a search at any length; an `OR` between two operators is left out with them. Text with spaces keeps the length rule, so a request that names someone by address still opens the composer. Chinese, Japanese, Thai, Lao, Khmer and Burmese write a whole request without spaces, so text in those scripts keeps the length rule; the script check is the one Cmd+K's command ranking used, now shared from `unspaced-script.ts`. The search docs say a single word stays a search on both surfaces.

## How it was found

The dev check of [#1248](https://github.com/macro-inc/macro-internal/pull/1248) typed a member's 36-character address into phone Search and got the composer. The `OR` case came from an independent review of the first commit.

## Prevention

`universal-input-mode.test.ts` checks that a long address, link and id, alone or after an operator or two operators joined by `OR`, stay a search. It also checks that a request with an address in it, and requests in Japanese, Chinese and Thai, still open the composer. `mobileSearchState.test.ts` checks that phone Search keeps a long address a search.

## Prior art

- [#13350](https://github.com/macro-inc/macro/pull/13350) (`2026-12-03-pr13350-stop-counting-operators-read-as-words-toward-the.md`): operators said how to search, not what, yet counted toward the length. Decide what counts from the parsed tokens, as this fix does for a single word and a joining `OR`.
- [#13742](https://github.com/macro-inc/macro/pull/13742): a quoted term is text to find. Keep the mode check on the search's own tokenizer, which this fix reuses.
- [#12161](https://github.com/macro-inc/macro/pull/12161): phone Search carries its own promotion state. The shared rule covers both phone Search and Cmd+K.
