---
pr: 12148
title: "fix(code-execution): list a string union's values when a program passes another"
date: 2026-11-25
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain.rs"
  - "crates/code_execution/src/domain/operations.rs"
  - "crates/code_execution/src/domain/operations/test.rs"
  - "crates/code_execution/src/domain/service.rs"
  - "crates/code_execution/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(code-execution): list a string union's values when a program passes another

[#12148](https://github.com/macro-inc/macro/pull/12148), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

When a program passes a string that an SDK string-literal union doesn't accept, the type checker names only the alias, for example `TS2322 [ERROR]: Type '"channelMessage"' is not assignable to type 'SearchType'.` The model then guesses again (`'channel_message'`, then `'channel'`), and each guess costs a rejected run and a repair turn. Over 7 days of production traffic this rejected programs about 31 times in about 29 agent sessions: `WorkspaceType` 17, `SearchType` 12, `SortDirection` 1.

## Fix

- After a TS2322 (assignment) or TS2345 (argument) diagnostic whose target is an SDK string union, the error adds a line with the union's values:

  ```
  TS2322 [ERROR]: Type '"channelMessage"' is not assignable to type 'SearchType'.
      at main.ts:5:51
    SearchType is one of: 'document', 'email', 'channel', 'project', 'call', 'calendar_event', 'agent_session', 'chat', 'company'.
  ```

- `sdk_string_literals` reads single-line `type X = 'a' | 'b';` declarations from the bundled SDK declarations and accepts either quote style.
  - When the same name is declared in several files, the SDK's own `src/` declaration wins over a generated one.
  - If the declarations still disagree, or a member isn't a plain string, there is no hint.
- The lookup is by name, so a program that declares its own type with an SDK union's name would get the SDK's values. This is rare and only adds a line of text.
- The README documents the new hint.

Red (stubbed lookup):

```
thread 'domain::service::test::a_string_outside_an_sdk_union_lists_the_values_it_takes' panicked ...
TS2322 [ERROR]: Type '"channelMessage"' is not assignable to type 'SearchType'.
test result: FAILED. 2 passed; 2 failed
```

Green: `code_execution` lib tests 25 passed (54 Deno-gated tests ignored), clippy, `cargo fmt --check` and `just check` clean.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
