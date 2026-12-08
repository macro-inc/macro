---
pr: 14518
title: "fix(email): preserve checklist state in sent messages"
date: 2026-12-07
area: "email"
crates:
  - "docs"
  - "email_utils"
  - "lexical-core"
  - "lexical_service"
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.test.ts"
  - "apps/web/src/features/email-compose/primitives/prepare-email-body.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/utils/setEditorStateFromHtml.ts"
  - "apps/web/tests/email-e2e/compose-body.spec.ts"
  - "apps/web/tests/email-e2e/ways-compose2-editor.spec.ts"
  - "crates/email/email_utils/src/sanitizer.rs"
  - "crates/email/email_utils/src/sanitizer/test.rs"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
  - "packages/lexical-core/README.md"
  - "packages/lexical-core/email-checklists.ts"
  - "packages/lexical-core/tests/list-transformers.test.ts"
  - "postmortems/2026/2026-12-07-pr14518-preserve-checklist-state-in-sent-messages.md"
  - "services/lexical_service/src/lib/html.test.ts"
  - "services/lexical_service/src/lib/html.ts"
severity: user-facing
source: written
---

# fix(email): preserve checklist state in sent messages

[#14518](https://github.com/macro-inc/macro/pull/14518), merged 2026-12-07.

## Symptom

Checked and unchecked checklist items arrived as indistinguishable bullets in
email sent through either the headless Markdown renderer or browser composer.
A saved draft could also reopen with its checked state lost.

## Root cause

Lexical exported checked state as ARIA attributes with no visible checkbox text.
Email clients did not render that state and the authored sanitizer stripped it.
The sanitizer's mixed-case checklist-type allowlist entry also failed to match
the lowercase attribute produced by HTML parsing. The browser's plain-text
export read only the first body block, omitting a later checklist entirely.

## Fix

Shared email postprocessing adds visible ☑/☐ marker spans and suppresses ordinary
checklist bullets. Editor import restores state from their data attribute and
removes the spans. Authored sanitization preserves the lowercase list marker;
received mail still strips editor metadata. Both email text exports retain
checkbox glyphs, and the browser includes all top-level body blocks. Browser
plain text separates sibling and nested list items and excludes quoted styles
without changing the HTML output.

## How it was found

Tracing the two email export paths and testing real Lexical output showed that
checked state existed only in ARIA. A parsed sanitizer regression also exposed
the mismatched allowlist casing.

## Prevention

Shared helper tests cover nesting, idempotence, ordinary lists, and unchanged
clipboard export. Service and composer regressions fail when marker conversion
is disabled; the composer test reimports sanitized state and exports again. A quoted-reply
regression fails with duplicate glyphs when its separate editable import omits
marker restoration. Reply/forward regressions keep CSS out of plain text;
sibling and nested list regressions pin item separators. The provider browser
scenario asserts both visible checkbox markers in the sent HTML, including
their checked and unchecked data attributes. The format-ribbon scenario also
requires the visible unchecked marker after sending through either provider.
Sanitizer tests pin list metadata preservation, script stripping, and visible
markers without editor metadata in received mail. The checklist-type assertion
failed before the allowlist correction.

## Prior art

- [#5711](https://github.com/macro-inc/macro/pull/5711): preserve inert editor markers through authored sanitization.
- [#13811](https://github.com/macro-inc/macro/pull/13811): keep headless exports safe without DOM-class globals.
- [#11233](https://github.com/macro-inc/macro/pull/11233): verify parsed sanitizer output.
- [#5079](https://github.com/macro-inc/macro/pull/5079): put email-specific normalization after editor export.
- [#601](https://github.com/macro-inc/macro/pull/601): draft export and restoration must be idempotent.
