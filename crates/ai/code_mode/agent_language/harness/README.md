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
"$DENO" task --config crates/ai/code_mode/agent_language/harness/deno.json check
"$DENO" test -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/harness_test.ts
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
"$DENO" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/differential.ts --reference-only
"$DENO" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/differential.ts --command '["deno","run","-A","--config","crates/ai/code_mode/agent_language/harness/deno.json","crates/ai/code_mode/agent_language/harness/scripts/stub.ts"]'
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
short recipe needs no corpus download. PR CI runs it (`Agent language
check`), and the nightly workflow runs the full corpora (`Agent language
nightly`); both are generated from
`tooling/xtask/crates/xtask_workflows/src/workflows/agent_language_*.rs` and
described in `../TESTING.md`.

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
  `packages/sdk/src` declarations, with ambient context and SDK types (every SDK
  class name is an ambient type, as the host declares them for `deno check`). It
  resolves each reported member-token location to declarations and maps the
  static receiver to table names, preserving subclasses, unions, namespaces and
  sub-object owners. `--sdk DIR` overrides the SDK source location. Each site is
  classified by comparing the checker's key set with Rust's:
  - `agree`: equal sets.
  - `over-report`: the checker's set is a strict subset. It is explained when
    every extra key is on a transitive table subclass (`class`/`extends`) of a
    checker receiver with the same member (Q7/N11 lists every subclass), on a
    union constituent the checker could not resolve the member on, or on a
    receiver TypeScript narrowed away by control flow (Q8: the analyzer does not
    narrow). Sites and extra keys are counted per explanation.
  - `mismatch`: a checker key is missing from Rust's set, a soundness failure.
  - `unresolved`: the checker named no key because TypeScript could not resolve
    the receiver (usually `any` after an upstream type error). No checker key
    can be missing, so it cannot show a soundness failure and does not fail. A
    Rust site with no member access at its location is counted apart
    (`unlocated`) and fails.

  An intersection receiver (`AgentVault<AgentWake> & AgentRunVault`, from an
  overloaded call TypeScript recovered) maps to the table receivers its members
  map to, by class, ignoring type arguments. The run exits nonzero only on a
  mismatch, an unexplained over-report or an unlocated site; every non-agreeing
  site is printed and written to `--out` for triage. It also prints each
  program's TypeScript diagnostics and counts the programs with any
  (`typeErrorPrograms`): static types of an ill-typed program are not reliable
  evidence. Section 8 examples 5 and 10 analyze but do not type-check against
  the real SDK, so the oracle runs on `../tests/fixtures/examples-typed/`,
  minimally fixed copies of every example (its README lists the fixes);
  `../tests/fixtures/examples/` stays the analyzer tests' input:

  ```sh
  just agent-language-oracles crates/ai/code_mode/agent_language/tests/fixtures/tables/sdk.json crates/ai/code_mode/agent_language/tests/fixtures/examples-typed
  ```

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
- `swc-logical-regroup`: `a || (b || c)` emitted as `a || b || c` (also `&&`,
  `??`), associative in value and evaluation order.
- `swc-block-wrap`: a lone statement under `if` or a loop emitted in braces.
- `swc-negated-literal`: `-(2 * x)` emitted as `-2 * x` (also `/`), exact for
  a numeric-literal left operand.

The emitted JavaScript is reparsed as JavaScript (`ts.ScriptKind.JS`), where
`a < b > (c)` is two comparisons. The old emitter also drops required
parentheses in a few places (`await (x => …)`, `(await e) ** n`, a statement
or concise body starting with `({`); Deno 2.9.6 keeps the first and the last,
and `(await e) ** n` is refused (E-PAREN) because Deno 2.9.6 drops those. The
program generator avoids all of them, so they stay failures here.

Explanations apply only when the strict Rust/TypeScript trees already agree.
Leading elisions, changed binding identity, moved holes and changed property
names remain failures.

## Generated programs

`crates/ai/code_mode/agent_language/src/generate` (cargo feature `generate`, on for the
crate's tests and examples) writes programs from section 2 of the spec, one-step
mutations of them, random kind tables, and SDK-calling programs drawn from a
kind table. `examples/generate.rs` writes them as JSONL:

```sh
cargo run -q -p agent_language --example generate -- --count 1000 --kind both > g.jsonl
cargo run -q -p agent_language --example generate -- --kind sdk --table T.json --count 1000 > s.jsonl
just agent-language-generated 500        # generated + mutated through differential.ts
just agent-language-oracles-generated 500 # SDK programs through both oracles
```

Every generated program must be accepted by both judges (`--reference-only`
counts `judgeRejected: 0` for `--kind generated`); a rejection is a generator
or reference bug. The reference follows the parser's decisions where the spec
left a choice: G4 reaches into inner brackets only for a `>` followed by `(`,
a template or a line break; template substitutions are separate levels; no
line break after `.`/`?.`; `return`/`break`/`continue` newline `;` is fine; S2
arity misuse and called S2 constants are E-NOTVALUE; TDZ uses (own initializer,
own pattern default, parameter default, `for…of` iterable, outside a nested
function) are E-NAME; reserved words are not type names; `export` precedes
`async`; `(await e) ** n` is E-PAREN.

## Harness self-check

On Deno 2.9.6, while the harness was built (the first figures against a
protocol stub, before the Rust CLI was integrated; the checker figures against
the CLI). They validate the harness and its fixtures; the agreement results for
the Rust parser and analyzer on the final commit are in `../TESTING.md` under
Results.

- Curated sample plus cases: 516 inputs, 218 expected-code checks, 246 accepted
  tree comparisons; all agree using the explicitly labelled protocol stub.
- Upstream corpus: 70,839 fetched programs (16,717 split TypeScript programs
  from 12,375 files; 54,122 Test262 files). Raw plus wrapped: 141,678 checks in
  63 seconds, 674 accepted; 668 exact transpiler trees, five explained renames,
  one explained older-emitter elision, zero unexplained differences.
- Real SDK checker: ten programs, 16 agreeing sites; all 16 incorrect-key
  mutations detected. Against the Rust CLI and `tables/sdk.json`:
  `examples-typed` has 57 sites, 56 agree, one over-report explained by
  narrowing (example 10's `content`, also with subclass keys), zero type errors;
  the original `examples` add example 10's `webUrl` over-report (explained by
  subclass) and two ill-typed programs. Fake runtime: 16 seeds, 72 observed
  request keys, zero missing keys; deliberate underreporting detected 18
  violations over four seeds.
- B2 fixture table: 64 seeds, 67,136 member and 221,524 value self-checks; zero
  invariant failures. Nine harness tests pass, including 2,000 streamed batch
  requests, 16 rewrite-classifier cases, checker site classification, killed
  infinite-loop handling, deep parser input and pinned-runtime elision behavior.

The harness's typecheck, lint and the privacy gate pass.
