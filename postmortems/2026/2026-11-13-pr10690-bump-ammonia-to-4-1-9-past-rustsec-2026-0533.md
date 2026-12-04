---
pr: 10690
title: "fix(deps): bump ammonia to 4.1.9 past RUSTSEC-2026-0533"
date: 2026-11-13
area: "deps"
crates: []
paths:
  - "Cargo.lock"
  - "Cargo.toml"
severity: user-facing
source: backfilled
---

# fix(deps): bump ammonia to 4.1.9 past RUSTSEC-2026-0533

[#10690](https://github.com/macro-inc/macro/pull/10690), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`cargo deny check` fails on `main`, and so on every pull request, since
[RUSTSEC-2026-0533](https://rustsec.org/advisories/RUSTSEC-2026-0533)
(GHSA-934p-vp7m-gx3c) was published against `ammonia` 4.1.8: incorrect handling
of SVG and MathML nested in each other's integration points can lead to mutation
XSS. Patched releases are 4.1.9 and 4.2.5.

## Fix

- `ammonia` 4.1.8 → 4.1.9 in `Cargo.lock`, and the workspace requirement in
  `Cargo.toml` to `4.1.9` so the lockfile cannot resolve an affected version.
  4.1.9 has the same dependencies as 4.1.8; 4.2.5 would also move `html5ever`
  to 0.40 and `cssparser` to 0.38, so it is left out. No new `deny.toml`
  exception, and `crates/workspace-hack` is unchanged.
- The upstream change ([rust-ammonia/ammonia#269](https://github.com/rust-ammonia/ammonia/pull/269))
  is one condition in `check_expected_namespace`: a MathML text integration
  point (`mi`, `mo`, `mn`, `ms`, `mtext`) now keeps only an `svg` element from
  the SVG namespace, and `foreignObject` only a `math` element from the MathML
  namespace.
- Sanitized output is unchanged. That condition is reached only when an element
  ammonia keeps is in the MathML or SVG namespace, and the cleaners in
  `crates/email_utils/src/sanitizer.rs` allow no MathML or SVG tags. Inputs run
  through `sanitize_email_html`, `sanitize_authored_html` and
  `sanitize_html_fragment` built against both versions gave identical output:

  | Inputs | Count | Differ |
  | --- | ---: | ---: |
  | html5lib tree-construction test inputs | 1,793 | 0 |
  | HTML files in this repository (templates, reply-trimming fixtures, seed bodies) | 197 | 0 |
  | `packages/email-renderer` fixtures | 7 | 0 |
  | Known MathML/SVG mutation-XSS inputs and variants, including the advisory's | 11 | 0 |
  | Generated MathML/SVG/raw-text tag soup | 200,000 | 0 |

  Builders configured like the advisory's examples do change on the same
  inputs (4 files, 5 generated inputs), so the comparison detects the fix where
  it applies. The `packages/email-renderer` snapshots render their own
  fixtures, not server output, so they do not depend on this version.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
