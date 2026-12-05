# Independent parser judges; small corpus suitable for PR CI.
agent-language-differential:
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/differential.ts

# Opt-in full upstream corpora (network on first run).
agent-language-differential-full:
    bash crates/agent_language/harness/scripts/fetch-corpora.sh
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/differential.ts --wrap crates/agent_language/harness/.corpora/full.jsonl

# Supply generated catalog or analyzer fixture table; optional corpus paths follow.
agent-language-oracles table *inputs="crates/agent_language/harness/corpus/accept crates/agent_language/harness/cases":
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/oracle-runtime.ts --table {{quote(table)}} {{inputs}}
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/oracle-checker.ts --table {{quote(table)}} {{inputs}}

# Generated programs (in the language) and one-step mutations of them through
# the differential harness; the same seed writes the same programs.
agent-language-generated count="500" seed="1":
    mkdir -p crates/agent_language/harness/.triage
    cargo run -q -p agent_language --example generate -- --count {{count}} --seed {{seed}} --kind both > crates/agent_language/harness/.triage/generated.jsonl
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/differential.ts --out crates/agent_language/harness/.triage/generated crates/agent_language/harness/.triage/generated.jsonl

# SDK-calling programs drawn from a kind table through both analyzer oracles.
agent-language-oracles-generated count="500" table="crates/agent_language/tests/fixtures/tables/sdk.json":
    mkdir -p crates/agent_language/harness/.triage
    cargo run -q -p agent_language --example generate -- --kind sdk --table {{quote(table)}} --count {{count}} > crates/agent_language/harness/.triage/sdk.jsonl
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/oracle-runtime.ts --table {{quote(table)}} --runs 4 crates/agent_language/harness/.triage/sdk.jsonl
    "${DENO:-deno}" run -A --config crates/agent_language/harness/deno.json crates/agent_language/harness/oracle-checker.ts --table {{quote(table)}} crates/agent_language/harness/.triage/sdk.jsonl
