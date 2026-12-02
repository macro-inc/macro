# Agent language corpus

Test programs for `accept` and `analyze`, written from
[GRAMMAR.md](../../GRAMMAR.md) and [RULES.md](../../RULES.md) independently of
the implementation. Each file holds one program; the first line says what to
expect.

| Directory | First line | Expectation |
| --- | --- | --- |
| `accept/` | anything (usually a comment saying what it covers) | `accept(source)` returns `{ ok: true }` |
| `reject/` | `// reject: <RULE>` | `accept(source)` returns `ok: false` and `errors[0].rule === RULE` |
| `analyze/` | `// calls: <a>, <b>, ...` | `analyze(source, config/sdk-slice.json)` returns `ok: true` and its set of `calls[].method` is exactly this list |
| `analyze/` | `// refuse: <RULE>` | `analyze(source, config/sdk-slice.json)` returns `ok: false` and `errors[0].rule === RULE` |

- `RULE` is `parse` (acorn rejects the text), `G` (it parses but uses syntax
  the grammar doesn't have), or a rule id from RULES.md (`S1`..`S8`,
  `F1`..`F4`, `D1`..`D4`, `B1`..`B3`, `T1`..`T10`). A `refuse` file may name a
  static rule: the analyzer runs the acceptor first.
- The `calls` list is sorted by UTF-16 code unit (JavaScript's default
  `sort()`), so handle types (`Document.rename`) come before namespaces
  (`tasks.create`).
- "First" error means errors sorted by source position, outer node first.
  Nearly every reject or refuse file has exactly one violation; the
  exceptions, and every place the spec allowed two rules, are listed in
  [AMBIGUITIES.md](AMBIGUITIES.md).
- Some files contain `\uXXXX` escapes in identifiers and strings on purpose;
  keep them as escapes when editing.

How the corpus was checked: every file was parsed with acorn 8
(`sourceType: "module"`, `allowReturnOutsideFunction`,
`allowAwaitOutsideFunction`); `parse` files fail and every other file parses.
Every `accept` and `calls` program was run, wrapped as RULES.md R1 says,
against a mock root built from `config/sdk-slice.json` that records each call
by its declaring type. No program threw, and no program made a call missing
from its `calls` line. The only listed calls that didn't run are in dead
branches, empty loops and unused functions, which the analysis must still
report.
