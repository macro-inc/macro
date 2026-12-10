# Independent parser judges; small corpus suitable for PR CI.
agent-language-differential:
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/differential.ts

# Opt-in full upstream corpora (network on first run).
agent-language-differential-full:
    bash crates/ai/code_mode/agent_language/harness/scripts/fetch-corpora.sh
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/differential.ts --wrap crates/ai/code_mode/agent_language/harness/.corpora/full.jsonl

# Supply generated catalog or analyzer fixture table; optional corpus paths follow.
agent-language-oracles table *inputs="crates/ai/code_mode/agent_language/harness/corpus/accept crates/ai/code_mode/agent_language/harness/cases":
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/oracle-runtime.ts --table {{quote(table)}} {{inputs}}
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/oracle-checker.ts --table {{quote(table)}} {{inputs}}

# Generated programs (in the language) and one-step mutations of them through
# the differential harness; the same seed writes the same programs.
agent-language-generated count="500" seed="1":
    mkdir -p crates/ai/code_mode/agent_language/harness/.triage
    cargo run -q -p agent_language --example generate -- --count {{count}} --seed {{seed}} --kind both > crates/ai/code_mode/agent_language/harness/.triage/generated.jsonl
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/differential.ts --out crates/ai/code_mode/agent_language/harness/.triage/generated crates/ai/code_mode/agent_language/harness/.triage/generated.jsonl

# SDK-calling programs drawn from a kind table through both analyzer oracles.
agent-language-oracles-generated count="500" table="crates/ai/code_mode/agent_language/tests/fixtures/tables/sdk.json":
    mkdir -p crates/ai/code_mode/agent_language/harness/.triage
    cargo run -q -p agent_language --example generate -- --kind sdk --table {{quote(table)}} --count {{count}} > crates/ai/code_mode/agent_language/harness/.triage/sdk.jsonl
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/oracle-runtime.ts --table {{quote(table)}} --runs 4 --timeout-ms 10000 crates/ai/code_mode/agent_language/harness/.triage/sdk.jsonl
    "${DENO:-deno}" run -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/oracle-checker.ts --table {{quote(table)}} crates/ai/code_mode/agent_language/harness/.triage/sdk.jsonl

# Fuzzing, mutation testing and coverage: crates/ai/code_mode/agent_language/TESTING.md.
# Tools come from the flake's pinned nixpkgs (`nix shell --inputs-from`).
# cargo-fuzz uses the stable toolchain with RUSTC_BOOTSTRAP=1 and no sanitizer
# (the crate forbids unsafe code, so ASan would add nothing).
_agent_language_tool := "nix shell --inputs-from " + quote(justfile_directory())
_agent_language_fuzz := "RUSTC_BOOTSTRAP=1 " + _agent_language_tool + " nixpkgs#cargo-fuzz -c cargo fuzz"

# libFuzzer is C++: its binaries need the libstdc++ they were linked against,
# which the dev shell does not put on the library path.
_agent_language_fuzz_setup := "set -euo pipefail; cd crates/ai/code_mode/agent_language; export LD_LIBRARY_PATH=\"$(nix build --inputs-from " + quote(justfile_directory()) + " --no-link --print-out-paths nixpkgs#stdenv.cc.cc.lib | head -n1)/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}\""

# Each agent_language fuzz target for 45 s from the committed corpus.
agent-language-fuzz seconds="45":
    #!/usr/bin/env bash
    {{ _agent_language_fuzz_setup }}
    {{ _agent_language_fuzz }} build --sanitizer none
    failed=()
    for target in parse_bytes parse_structured analyze_structured roundtrip; do
        # New inputs go to fuzz/target/corpus, crashes to fuzz/artifacts.
        mkdir -p "fuzz/target/corpus/$target"
        {{ _agent_language_fuzz }} run --sanitizer none "$target" "fuzz/target/corpus/$target" "fuzz/corpus/$target" -- -max_total_time={{ seconds }} -timeout=10 -print_final_stats=1 || failed+=("$target")
    done
    if (( ${#failed[@]} )); then echo "fuzz targets with a crash: ${failed[*]}" >&2; exit 1; fi

# One agent_language fuzz target for longer; extra args go to libFuzzer.
agent-language-fuzz-long target="parse_bytes" seconds="600" *args:
    #!/usr/bin/env bash
    {{ _agent_language_fuzz_setup }}
    mkdir -p "fuzz/target/corpus/{{ target }}"
    {{ _agent_language_fuzz }} run --sanitizer none {{ target }} "fuzz/target/corpus/{{ target }}" "fuzz/corpus/{{ target }}" -- -max_total_time={{ seconds }} -timeout=10 -print_final_stats=1 {{ args }}

# Mutation testing of agent_language's parser, rules and analyzer.
agent-language-mutants jobs="16" *args:
    {{ _agent_language_tool }} nixpkgs#cargo-mutants -c cargo mutants --config crates/ai/code_mode/agent_language/.cargo/mutants.toml -p agent_language --jobs {{ jobs }} --output target/agent_language-mutants {{ args }}

# Line, region and branch coverage of agent_language's tests.
agent-language-coverage:
    #!/usr/bin/env bash
    set -euo pipefail
    # llvm-cov and llvm-profdata of the LLVM that rustc is built on.
    llvm=$(nix build --inputs-from . --no-link --print-out-paths nixpkgs#llvmPackages_21.llvm | head -n1)
    export LLVM_COV="$llvm/bin/llvm-cov" LLVM_PROFDATA="$llvm/bin/llvm-profdata" RUSTC_BOOTSTRAP=1
    # HTML in target/llvm-cov/html; the summary table on stdout.
    {{ _agent_language_tool }} nixpkgs#cargo-llvm-cov -c cargo llvm-cov -p agent_language --branch --html
    {{ _agent_language_tool }} nixpkgs#cargo-llvm-cov -c cargo llvm-cov report -p agent_language --branch --ignore-filename-regex 'src/generate|/test\.rs$|/tests/'

# Everything a reviewer runs locally, in sequence (about 10 minutes; mutants
# only with `mutants="true"`, about 35 more). Needs DENO=<Deno 2.9.6>.
agent-language-all mutants="false":
    cargo test -p agent_language
    cargo clippy -p agent_language --all-targets --all-features -- -D warnings
    "${DENO:-deno}" test -A --config crates/ai/code_mode/agent_language/harness/deno.json crates/ai/code_mode/agent_language/harness/harness_test.ts
    just agent-language-differential
    just agent-language-generated 500
    just agent-language-oracles crates/ai/code_mode/agent_language/tests/fixtures/tables/sdk.json crates/ai/code_mode/agent_language/tests/fixtures/examples-typed
    just agent-language-oracles-generated 300
    just agent-language-fuzz 30
    just agent-language-coverage
    if [ "{{mutants}}" = "true" ]; then just agent-language-mutants; fi
