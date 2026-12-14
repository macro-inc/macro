# Testing agent_language beyond `cargo test`

Fuzzing, mutation testing and coverage for the parser, the static rules and
the analyzer. The unit, production, rule and property tests run with
`just rust-test -p agent_language`; the TypeScript-side judges are in
[`harness/`](harness/README.md).

## Recipes

From the repository root, inside `nix develop`. The tools come from the
flake's pinned nixpkgs (`nix shell --inputs-from .`), nothing to install.

| Recipe | What it does |
| --- | --- |
| `just agent-language-fuzz [seconds=45]` | Builds the fuzz targets and runs each for `seconds` from the committed corpus plus what earlier local runs kept in `fuzz/target/corpus` (CI-style short run); runs every target and fails at the end if any crashed. |
| `just agent-language-fuzz-long [target=parse_bytes] [seconds=600] [libFuzzer args]` | One target for longer, e.g. `just agent-language-fuzz-long roundtrip 1800 -fork=8 -ignore_crashes=1`. |
| `just agent-language-mutants [jobs=16] [args]` | cargo-mutants over `src/parser*`, `src/rules*`, `src/analyze*` ([config](.cargo/mutants.toml)); report in `target/agent_language-mutants/mutants.out/`. About 35 minutes at 16 jobs. |
| `just agent-language-coverage` | cargo-llvm-cov over `cargo test -p agent_language`: line, region and branch numbers per file, HTML in `target/llvm-cov/html`. |
| `just agent-language-generated [count=500] [seed=1]` | `count` generated programs and `count` one-step mutations through the differential harness (needs `DENO`, Deno 2.9.6). |
| `just agent-language-oracles-generated [count=500] [table]` | SDK-calling programs drawn from a kind table through the runtime and TypeScript-checker oracles. |
| `just agent-language-all [mutants=false]` | All of the above in sequence for a reviewer (about 10 minutes; mutants add 35). |

**Nightly flags without a nightly toolchain.** cargo-fuzz and
`cargo llvm-cov --branch` need unstable rustc flags. They run on the
repository's stable 1.94 toolchain with `RUSTC_BOOTSTRAP=1`; cargo-fuzz runs
with `--sanitizer none` (the crate forbids `unsafe`, so AddressSanitizer
would find nothing a panic doesn't). libFuzzer is C++, so the fuzz recipes
put the pinned `stdenv.cc.cc.lib` on `LD_LIBRARY_PATH`. Coverage uses
`llvmPackages_21.llvm`'s `llvm-cov`/`llvm-profdata` (rustc 1.94 is built on
LLVM 21). The repository's `rust-toolchain.toml` has no `llvm-tools`.

## Generated programs and property tests

`src/generate` (feature `generate`, on for the crate's own tests and
examples through a self dev-dependency) holds a grammar-based generator
written from section 2 of the spec, not from the parser: every production is
reachable; programs keep G5, G1, G2 (no line break at a restricted spot),
G4, scoping S1–S5 (fresh names, shadowing only of names not yet used in the
scope, hidden while their initializer is written) and ASCII. Choices come from
`arbitrary::Unstructured`; when the bytes run out every choice takes its
first, smallest option, so generation always ends. One program renders in a
compact, a pretty or a random layout (spaces, line breaks where G2 allows,
comments), which must all read as one tree. `mutate` changes one step (token
deleted, swapped, duplicated; a section 6/7 construct inserted; `.p` to
`['p']`; a `;` dropped; a line break at a G2 spot; non-ASCII; a `\u` escape in
a name; a prefix such as `#!` or `<!--`; deep nesting). `sdk_program` tracks
kinds through a kind table to write SDK-calling programs the analyzer
accepts. `tests/generated.rs` holds the property tests (256 cases each,
`PROPTEST_CASES` for more) and the adversarial nesting timing test.

Where the generator steers away from legal shapes, it is for a judge, not for
the language: `(await e) ** n` (E-PAREN since Deno 2.9.6 drops its
parentheses), and three shapes the harness's older SWC emitter mis-prints
(`await (x => …)`, a statement or concise body starting with `({`, shadowing a
function's own name).

## CI

`Agent language check` (`agent_language_check.yml`, from
`tooling/xtask/crates/xtask_workflows/src/workflows/agent_language_check.rs`)
is a path-filtered, gating `PR CI` call: `cargo test -p agent_language`, the
curated differential, 500 generated plus 500 mutated programs through the
differential, and 30 s per fuzz target. `Agent language nightly` (07:00 UTC
and by hand) runs the upstream corpora, 20,000 generated programs, 2,000 SDK
programs through both oracles, the property tests at 20,000 cases, 10 minutes
per fuzz target, and mutants (reported, never failing the run).

## Fuzz targets

`fuzz/` is a cargo-fuzz crate outside the workspace (like
`crates/password_import/fuzz`). It depends on this crate with the `generate`
feature. Every target runs the library on a thread with a 2 MB stack (the
size `MAX_DEPTH` is set for), checks that a refusal has at least one
diagnostic, that every span lies inside the input on character boundaries
with the right line and column, and that each diagnostic renders.

| Target | Input | Checks |
| --- | --- | --- |
| `parse_bytes` | raw bytes (lossy UTF-8) | `parse` never panics; CPU time under 20 ms + 4 µs per byte (a hang or super-linear blowup goes over); accepted programs print with `ts_tree` and go through `analyze` (fixture table). |
| `parse_structured` | `GeneratedSource` or `MutatedSource` | a generated program is accepted (a refusal prints the program and the diagnostic); a mutated one is accepted or refused with good spans; time budget. |
| `analyze_structured` | generated program (sometimes mutated, rendered compact, pretty or random) and the fixture table or `generate::table` | the generated table loads; `analyze` is deterministic; an accepted program's every call site is in `methods` (request) or `free`; at most 20 diagnostics; an unmutated program passes `parse`. |
| `roundtrip` | one generated program, rendered compact and random, plus a mutation | both renderings parse to the same `ts_tree` and printing is deterministic; same analysis (positions aside); `parse` and `analyze` agree: a parse refusal is exactly analyze's refusal, and after an accepted parse `analyze` equals `analyze_module` and refuses only with analyzer codes. |

The committed seeds are in `fuzz/corpus/<target>/seed-*` (the section 8
examples, section 6 attacks, samples of the harness's `cases/` and `corpus/`,
random byte strings for the structured targets, and minimized finds). New
inputs a run finds go to `fuzz/target/corpus/` and crashes to
`fuzz/artifacts/`, both ignored. To reproduce or minimize a crash, from
`crates/ai/code_mode/agent_language` (with the recipe's environment):
`cargo fuzz run --sanitizer none <target> fuzz/artifacts/<target>/<file>`,
`cargo fuzz tmin --sanitizer none <target> <file>`.

Throughput is low for a parser because the lexer's many short string
comparisons all go through libFuzzer's comparison hooks: `parse_bytes`
runs about 3,500 inputs a second, the structured targets 40 to 200 (each
input generates and renders a program of up to 3,000 tokens and parses it
several times).

## Results

Measured 2026-12-05 on commit cedd701007 (after review 1's fixes), inside
`nix develop` with `DENO` = Deno 2.9.6. "Unexplained" means a disagreement
that is not a named, explained category; every run below has 0.

| Check | Command | Result |
| --- | --- | --- |
| Crate tests | `just rust-test -p agent_language -p sdk_catalog` | all green (15 binaries); `sdk_catalog --no-default-features` green |
| Lints | `just clippy -p agent_language -p sdk_catalog --all-targets --all-features -- -D warnings`, `just check` | clean |
| Curated + hand cases vs TypeScript judges | `just agent-language-differential` | 564 programs, 564 agree (0 soundness, 0 exactness, 0 tree); codes 236/236; Deno-transpiler trees 268/268 |
| Upstream corpora (TypeScript v5.9.3 conformance + compiler, Test262; raw and wrapped in `main`) | `just agent-language-differential-full` | 141,678 inputs, 141,678 agree (0/0/0); 767 accepted, Deno-transpiler trees 761 exact + 6 explained (5 hygienic renames, 1 trailing binding elision by the older deno_ast in @deno/emit) |
| Generated + mutated programs | `just agent-language-generated 5000` | 10,000 programs, 10,000 agree (0/0/0); 5,603 accepted; Deno-transpiler leg 3,018 exact + 2,585 explained SWC rewrites, 0 unexplained |
| Runtime-recording oracle, generated SDK programs, fixture table | `just agent-language-oracles-generated 1000` | 4,000 runs, 0 soundness bugs (recorded request keys always within the report) |
| Runtime-recording oracle, generated SDK programs, real generated table | `just agent-language-oracles-generated 1000 <kinds.json>` | 4,000 runs, 11,496 request keys observed, 0 soundness bugs |
| TypeScript-checker oracle (real SDK declarations) | same recipes | fixture table: 5,229 sites, 5,222 agree, 7 unresolved by TS, 0 mismatch; real table: 4,967 sites, 4,947 agree, 1 over-report explained (subclass), 19 unresolved, 0 mismatch |
| Section 8 examples (type-correct copies) | `just agent-language-oracles crates/ai/code_mode/agent_language/tests/fixtures/tables/sdk.json crates/ai/code_mode/agent_language/tests/fixtures/examples-typed` | runtime 0 soundness bugs; checker 57 sites, 56 agree, 1 over-report explained (no narrowing), 0 mismatch |
| Fuzzing | `just agent-language-fuzz 60` | 4 targets x 60 s, 0 crashes |

Not rerun on this commit: mutation testing (machine too loaded for a full
run; latest numbers below: parser 84% caught of viable, 91% with timeouts;
rules 92%; analyzer about 76% after the gap tests, most remaining misses in
the data-method and built-in tables or equivalent mutants) and coverage
(92.5% lines, 88.7% branches before the review fixes).

## Earlier measurements (2026-12-04)

Taken while the work was in progress, before the review fixes; they show how
the finds and test gaps below were found. The numbers for the shipped code
are under Results.

### Fuzzing

Each target for 5 minutes with `-fork=4 -ignore_crashes=1` (four worker
processes), on a busy 96-core machine, after the finds below were fixed or
recorded:

| Target | Inputs run | Time | Coverage (edges / features) | Corpus | Crashes |
| --- | --- | --- | --- | --- | --- |
| `parse_bytes` | 3,030,338 | 308 s | 8,192 / 27,185 | 3,740 | 0 |
| `parse_structured` | 161,164 | 304 s | 6,828 / 34,185 | 3,224 | 0 |
| `analyze_structured` | 67,038 | 305 s | 11,643 / 51,085 | 4,134 | 0 new (the `.then()` find's seed, before its fix) |
| `roundtrip` | 21,967 | 301 s | 12,157 / 49,371 | 3,600 | 1: the `.then()` find again, before its fix |

An earlier 5-minute round of each (3.75 M, 229 k, 119 k and 47 k inputs) is
where the finds came from. Finds, each with a seed (`seed-find-*`) and a
regression test:

| Find | Target | Owner | Test |
| --- | --- | --- | --- |
| `({ [0]: 0 })`: a parenthesized object literal with a computed key was refused as a destructuring pattern (E-SYNTAX). Fixed in the parser. | `parse_structured` | parser | `tests/productions/expressions.rs` `parenthesized_object_with_computed_key` |
| `.then()`, `.catch()`, `.finally()` with no callback: E-ARG at a default span (line 0, column 0) saying "more arguments than `.then` takes". Fixed in the analyzer (a92de2224f): the diagnostic points at the call. | `analyze_structured`, `roundtrip` | analyzer | `tests/messages.rs` `promise_method_without_a_callback_points_at_the_call` |

Both finds are fixed and their seeds pass, so `just agent-language-fuzz` and
the CI fuzz step run clean. The first round's wall-clock budget also tripped
on three inputs that take 3 to 7 ms; the budget now counts thread CPU time.

### Mutation testing

Before the gap work below: `just agent-language-mutants` (16 jobs, 35 min
wall time on the busy machine, base `d0fb58e292`, before the computed-key
parser fix): 2,173
mutants, **1,147 caught, 394 missed, 631 unviable, 1 timeout**. cargo-mutants
exits 3 when any mutant is missed.

| Area | Mutants | Caught | Missed | Timeout | Unviable | Caught / viable |
| --- | --- | --- | --- | --- | --- | --- |
| `src/parser*` | 1,185 | 574 | 118 | 0 | 493 | 83% |
| `src/rules*` | 218 | 144 | 18 | 1 | 55 | 88% |
| `src/analyze*` | 770 | 429 | 258 | 0 | 83 | 62% |

By file, missed of viable: analyzer `methods.rs` 60/95, `stmt.rs` 44/122,
`expect.rs` 31/49, `builtins.rs` 27/57, `expr.rs` 20/83, `function.rs`
18/57, `messages.rs` 18/60, `call.rs` 17/69; parser `expressions.rs`
31/222, `types.rs` 30/79, `lexical.rs` 24/218, `parser.rs` 14/51,
`statements.rs` 13/92; rules `angles.rs` 13/49. Most parser and rules
survivors are span arithmetic (`+ 1` to `- 1` or `* 1`) and message text.
Survivors that are test gaps (sent to the builders):

- `analyze/stmt.rs:491` `update` replaced by `()`: nothing refuses `t++` on a
  `Task`, `task.name++`, or `++` on a `const` (guards at 500, 510, 529 too).
- `analyze/stmt.rs:373` `not_assignable`, `:465` `not_index` replaced by
  `()`, and the `assign_member` guards at 414, 437, 440.
- `analyze/prescan.rs:34, 49, 58, 81, 155`: K-BIND's pre-scan of writes
  inside parameter defaults, `const` initializers, destructuring defaults and
  call arguments (e.g. an arrow in a `const` initializer that writes a string
  to a `let` later used as an index must keep that `let` from being an index).
- `analyze/stmt.rs:565, 566` (`for await` vs `for of` guards), `:807, 842`
  (destructuring data-likeness).
- `analyze/call.rs:430` (spreading a non-data value into an SDK call),
  `:695` (`not_a_callback`).
- `analyze/expect.rs:139, 175, 221` (`fresh_list`, `fresh_record`, `field`
  forced true or false); `analyze/annot.rs:62, 64` (`Array<T>`,
  `ReadonlyArray<T>`, `AsyncIterable<T>` annotations); `analyze/scope.rs:62`
  (`Scopes::pop`: no test uses an outer binding after an inner block shadows
  it).
- `parser.rs:293, 311` (`> MAX_DEPTH` to `>=`: the exact limit is untested),
  `parser/expressions.rs:196` (`Speculation::drop`), `:137, 167-182`
  (type arguments after `?.` chains), `parser/lexical.rs:750` (`\` then a line
  break in a regex), `:696` (`$` without `{` in a template), `:849-860`
  (integer literals over 127 bits), `parser/statements.rs:180, 603`,
  `rules/angles.rs:144, 156, 178` (G4 in parameters, binding targets, array
  elements), `rules/context.rs:115, 165`.

After the gap work (tests only, plus the bracket scan that replaced the
speculative arrow parsing), the same configuration over the parser and rules
at `750efe64ad` (`brackets.rs` at `956d1b1e3a`, after its unit tests) and over
the analyzer files the gaps named at `42b3458e11` (with
`tests/analyzer_gaps.rs`):

| Area | Caught | Missed | Timeout | Caught / viable | With timeouts |
| --- | --- | --- | --- | --- | --- |
| `src/parser*` (at `750efe64ad`) | 785 | 84 | 71 | 84% | 91% |
| `src/rules*` | 150 | 12 | 1 | 92% | 93% |
| `analyze/methods.rs` | 72 | 23 | 0 | 76% | 76% |
| `analyze/expect.rs` | 30 | 19 | 0 | 61% | 61% |
| `analyze/builtins.rs` | 38 | 19 | 0 | 67% | 67% |
| `analyze/annot.rs` | 10 | 5 | 0 | 67% | 67% |
| `analyze/scope.rs` | 7 | 0 | 0 | 100% | 100% |

Parser files: `expressions.rs` 98%, `lexical.rs` 97%, `patterns.rs` and
`statements.rs` 100%, `parser.rs` 90%, `types.rs` 86%; `brackets.rs` 60%
(97% with timeouts: index mutants that make the scan loop forever) after its
unit tests. Most remaining parser survivors cannot change behaviour
(`PError::or` is never consulted; `|` and `^` on zero bits). A rerun after
the review fixes goes under Results.

### Coverage

`just agent-language-coverage` over `cargo test -p agent_language`
(`src/generate` and test modules excluded), with the generated-program and
SDK-program property tests (`tests/generated.rs`) and the parser's bracket
scan merged:

| Area | Lines | Regions | Branches |
| --- | --- | --- | --- |
| `src/parser*` | 98.6% (3,291/3,337) | 96.8% | 93.5% (748/800) |
| `src/rules*` | 99.3% (1,282/1,291) | 97.1% | 91.2% (239/262) |
| `src/analyze*` | 84.5% (3,600/4,261) | 84.4% | 80.5% (530/658) |
| other | 96.1% (1,196/1,244) | 96.5% | 95.8% (115/120) |
| **total** | **92.5%** | **92.0%** | **88.7%** (1,632/1,840) |

Lowest files (lines): `analyze/methods.rs` 54%, `analyze/expect.rs` 67%,
`analyze/builtins.rs` 79%, `analyze/stmt.rs` 85%.

Before those tests (base `d0fb58e292` plus the first parser fixes):

| Area | Lines | Regions | Branches | Functions |
| --- | --- | --- | --- | --- |
| `src/parser*` | 98.2% (3,056/3,112) | 96.3% | 92.2% (638/692) | 99.0% |
| `src/rules*` | 98.9% (1,277/1,291) | 96.2% | 89.7% (235/262) | 99.1% |
| `src/analyze*` | 75.8% (3,231/4,261) | 75.1% | 66.4% (437/658) | 89.1% |
| other (`ast`, `diagnostic`, `kinds`, `table`, `ts_tree`, `lib`) | 94.5% | 94.7% | 90.0% | 92.2% |
| **total** | **88.2%** (8,740/9,908) | **87.8%** | **81.9%** (1,418/1,732) | 94.1% |

Lowest files (lines / branches): `analyze/builtins.rs` 44% / 45%,
`analyze/methods.rs` 50% / 44%, `analyze/expect.rs` 58% / 53%,
`analyze/stmt.rs` 71% / 63%, `analyze/function.rs` 83% / 68%,
`ast.rs` 58% (helpers only the generator uses).
