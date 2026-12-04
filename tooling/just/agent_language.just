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
