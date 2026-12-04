---
pr: 13353
title: "fix(convert): load documents in batch mode so damaged ones fail fast"
date: 2026-12-03
area: "convert"
crates:
  - "convert_service"
paths:
  - "Cargo.lock"
  - "nix-support/root-cargo-output-hashes.nix"
  - "services/convert_service/AGENTS.md"
  - "services/convert_service/Cargo.toml"
  - "services/convert_service/src/process/convert.rs"
  - "services/convert_service/src/process/test.rs"
severity: user-facing
source: backfilled
---

# fix(convert): load documents in batch mode so damaged ones fail fast

[#13353](https://github.com/macro-inc/macro/pull/13353), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Some Word files never convert because LibreOffice stops to ask a question nobody answers. When it loads a damaged package (a truncated `.docx`, one missing `[Content_Types].xml` or `_rels/.rels`, or a `.doc` that is really a partial zip), it opens its "repair this file?" dialog and waits. The conversion child has no one to answer, so it sits until the timeout kills it (30 s for a PDF export, 120 s for a legacy upgrade), the message comes back five minutes later and hangs again, and the file stays pending. About half of the conversions that hang on both attempts look like this.

## Fix

LibreOfficeKit's `documentLoadWithOptions` takes load options, and `Batch=true` tells LibreOffice to cancel the dialogs it would open in the child from then on, so a damaged package fails right away with `loadComponentFromURL returned an empty reference`. The bindings only exposed the plain `documentLoad`, so macro-inc/rs-libreoffice-bindings#1 adds `Office::load_document_with_options`, and the conversion child calls it with `Batch=true`.

On the service's runtime image, the five damaged files hang until a 30 s timeout without the change and fail in about 0.6 s with it. Valid files are unaffected: three sample `.docx` and `.doc` files convert to identical output either way, and the existing `.doc`, `.xls` and `.ppt` upgrade and export tests pass.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
