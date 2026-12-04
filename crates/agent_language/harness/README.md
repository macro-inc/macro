# Agent language differential harness

Independent section-2 judges and section-3.7 analyzer oracles. Implementation is
based on `docs/design/agent-language.md` and TypeScript's AST, not the Rust
parser or analyzer. No kind table is consulted by `reference.ts`.

Run from the repository root inside `nix develop` (for Cargo and just). Set
`DENO` to a Deno 2.9.6 executable; recipes default to `deno` on PATH. The
machine's `nix shell nixpkgs#deno` currently supplies 2.8.3, so verify the
version. Locally, 2.9.6 is available at
`/nix/store/dmpx25lb0z4d3ym5ianh030b28fn18dc-deno-2.9.6/bin/deno`.

```sh
export DENO=/path/to/deno-2.9.6
just agent-language-differential
just agent-language-differential-full
just agent-language-oracles path/to/kinds.json
"$DENO" task --config crates/agent_language/harness/deno.json check
"$DENO" test -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/harness_test.ts
```

`npm:typescript@5.9.3` is deliberately pinned: the repository's TypeScript 7.x
has no JavaScript compiler API. `syntax-kinds.json` freezes descriptive names
instead of enum aliases; regenerate with `scripts/syntax-kinds.ts` only when the
compiler version changes. The tree format is
`../tests/differential/TREE_FORMAT.md`.

The third parser leg uses `jsr:@deno/emit@0.46.0`, embedding `deno_ast@0.42.0`.
This is a separately implemented SWC parser/transpiler, **not the exact parser
build in Deno 2.9.6**. It strips types, then TypeScript parses the emitted JS.
Only this comparison unwraps parentheses on both sides. Explained SWC rewrites
are counted separately; all other differences fail. The runtime oracle loads
original TypeScript through Deno 2.9.6 itself.

## Inputs and outputs

Each runner takes directories, `.ts`/`.js` files, or streamed JSONL rows:
`{"id":"stable-name","src":"...","expected":{"accepted":false,"code":"E-SEMI"}}`.
`expected` is optional and reserved for independently authored cases; generated
B4 inputs need only `id` and `src`. The default short run uses the curated
sample and hand cases. Hand cases include expected codes only when unambiguous.

`differential.ts` uses one persistent `check --batch` Rust process with bounded
in-flight input. It compares acceptance against both TypeScript parser
diagnostics and the allow-list/static-rule reference checker, then compares
erased trees. Counts distinguish soundness (Rust accepts/judges reject),
exactness (Rust rejects/judges accept), tree differences, and handwritten
case/code agreement. Every mismatch is written to `.triage/differential/` with
the source, actual and expected results. Use `--out DIR` to retain separate
runs; files from previous runs are not deleted. Exit status is nonzero for
unexplained differences.

Before Rust dependencies land, test plumbing explicitly (these do **not**
validate Rust):

```sh
"$DENO" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/differential.ts --reference-only
"$DENO" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/differential.ts --command '["deno","run","-A","--config","crates/agent_language/harness/deno.json","crates/agent_language/harness/scripts/stub.ts"]'
```

`--command` is a JSON argument array, never shell-evaluated. Both analyzer
oracles also accept it. The runtime oracle additionally accepts `--results FILE`
for an explicitly synthetic/precomputed batch report. Files under `fixtures/`
demonstrate that mode and exercise kinds independently of the real SDK; they are
not claimed Rust reports or a production catalog.

## Corpora

`scripts/fetch-corpora.sh` fetches TypeScript v5.9.3's conformance/compiler
tests and Test262 commit `b0f0d0972a66d8d35665c16edba725889faef15b`. Downloads,
upstream licenses, split programs and counts stay in gitignored `.corpora/`.
TypeScript `// @filename:` sections become separate inputs and `// @` directives
are removed. The curated files are original programs, not wholesale upstream
copies.

The full recipe checks raw inputs and `main`-wrapped bodies (`--wrap`), because
almost every raw upstream program lacks G5's entry point. Wrapping is an
explicit fixture transformation, not a claim that the original conformance test
is valid. This opt-in/network-dependent run is intended for nightly work. The
short recipe needs no corpus download and is suitable for PR CI. Workflow wiring
is external to this harness.

## Analyzer oracles

- `oracle-runtime.ts --table T --runs 16`: a deterministic fake class for each
  receiver, random JSON/containers/receiver choices, hidden-member rejection,
  request-recording calls/getters and recursive table-kind checks. Every
  observed request must belong to `analysis.methods`; violations include source,
  seed and missing key. `--self-check --runs 64` checks every table member
  without programs. Each program seed runs in a fresh permission-denied Deno
  subprocess with a killable deadline (`--timeout-ms`, default 2000). Exceptions
  are allowed; timeouts and fake invariant failures are separately counted and
  fail the run. Incremental recording retains requests before exceptions or
  timeouts. This fake self-check establishes T1–T4 for the fake, not correctness
  of the real SDK table.
- `oracle-checker.ts --table T`: the TypeScript checker loads real
  `packages/sdk/src` declarations, with ambient context and SDK types. It
  resolves each reported member-token location to declarations and maps the
  static receiver to table names, preserving subclasses, unions, namespaces and
  sub-object owners. It reports agreements, mismatches and unresolved sites
  separately. `--sdk DIR` overrides the SDK source location. Casts, narrowing or
  conservative subclass sets can legitimately differ from the analyzer; those
  remain visible for triage.

Both oracles skip analyzer-rejected programs. Use the generated catalog when
available, otherwise the analyzer fixture table. `oracle-checker-smoke.ts`
checks real SDK declarations without Rust. `harness_test.ts` verifies mutation
detection, batch streaming, parser regressions, literal/tree payloads and
timeout handling.

Explained transpiler categories (still written to triage):

- `swc-hygienic-rename`: SWC renames local bindings; a separate checker verifies
  alpha-equivalence, including reference identity, while preserving property and
  exported names.
- `swc-trailing-binding-elision`: older deno_ast in @deno/emit drops trailing
  binding elisions; pinned Deno 2.9.6 runtime verified not to. The test checks
  iterator advancement in both `.ts` and JavaScript. This is an older-emitter
  divergence, not a general semantics-preserving rewrite.

Explanations apply only when the strict Rust/TypeScript trees already agree.
Leading elisions, changed binding identity, moved holes and changed property
names remain failures.

## Verification snapshot

On Deno 2.9.6, before the Rust CLI was available:

- Curated sample plus cases: 516 inputs, 218 expected-code checks, 246 accepted
  tree comparisons; all agree using the explicitly labelled protocol stub.
- Upstream corpus: 70,839 fetched programs (16,717 split TypeScript programs
  from 12,375 files; 54,122 Test262 files). Raw plus wrapped: 141,678 checks in
  63 seconds, 674 accepted; 668 exact transpiler trees, five explained renames,
  one explained older-emitter elision, zero unexplained differences.
- Real SDK checker: nine programs, 15 agreeing sites; all 15 incorrect-key
  mutations detected. Fake runtime: 16 seeds, 72 observed request keys, zero
  missing keys; deliberate underreporting detected 18 violations over four
  seeds.
- B2 fixture table: 64 seeds, 67,136 member and 221,524 value self-checks; zero
  invariant failures. Eight harness tests pass, including 2,000 streamed batch
  requests, 16 rewrite-classifier cases, killed infinite-loop handling, deep
  parser input and pinned-runtime elision behavior.

These figures validate the independent harness and fixtures. They are not Rust
parser/analyzer agreement results; run the recipes against the integrated CLI
before enabling its CI gate. `just check` currently reports unused dependencies
in the pre-existing `agent_language` skeleton; harness typecheck/lint and the
privacy gate pass.
