---
pr: 12552
title: "fix(agent): cache the system prompt on OpenAI Responses models"
date: 2026-12-02
area: "agent"
crates:
  - "agent"
  - "agent_inmem"
paths:
  - "crates/agent/AGENTS.md"
  - "crates/agent/src/model/openai.rs"
  - "crates/agent/src/test/agent_loop/test_prompt_cache.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs"
severity: user-facing
source: backfilled
---

# fix(agent): cache the system prompt on OpenAI Responses models

[#12552](https://github.com/macro-inc/macro/pull/12552), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Every `openai/gpt-6.2-sol` call (Auto's mid model) bills about 20.5k input tokens uncached. The number stays the same no matter how far a session has gone: the cached part grows turn by turn, but this block never does. Since gpt-6.2-sol launched, it has been 35–54% of that model's cost.

The cause is the top-level `instructions` field of the Responses API. gpt-6.2-sol bills `instructions` uncached on every call, while `tools` and `input` are cached. Rig moved our whole system prompt into `instructions`, which is exactly that ~20k-token block. The tool schemas are not the problem: they cache.

**Probe** (raw Responses API with the dev key, `reasoning.effort=low`, a 4.2k-word system text, six tools of 700 words each; uncached = `input_tokens − cached_tokens − cache_write_tokens`):

| gpt-6.2-sol | call 1 uncached / write | call 2 (same) uncached / read | call 3 (+turn) uncached / read |
| --- | --- | --- | --- |
| text in `instructions`, no tools | 5,495 / 3,895 | 5,495 / 3,895 | 5,495 / 3,895 |
| text in `instructions`, plus tools | 5,492 / 9,679 | 5,492 / 9,679 | 5,492 / 9,679 |
| text as the first `system` item of `input`, plus tools | 3 / 15,155 | 3 / 15,155 | 3 / 15,155 |

The other OpenAI models we route to (call 3, after a warm-up):

| model | `instructions` uncached / read | first `system` input item uncached / read |
| --- | --- | --- |
| gpt-5.4-mini | 158 / 9,216 | 300 / 14,848 |
| gpt-5.5 | 136 / 9,344 | 88 / 15,104 |
| gpt-6-astra | 3 / 9,487 | 3 / 15,266 |
| gpt-6-luna | 3 / 9,456 | 3 / 15,171 |

Only gpt-6.2-sol has the quirk. Every model caches the system-item placement at least as well, so the change applies to all Responses models instead of being scoped by model.

**The production loop, before and after** (`measure_openai_prompt_cache*` below: real tools and system prompt, dev key):

| | before: uncached / cache read per call | after: uncached / cache read per call |
| --- | --- | --- |
| LoadTools session, calls 4–10 | 19,318 / 1,148 → 1,808 | 3 / 20,036 → 20,410 |
| sibling session 2, last call | 19,328 / 2,557 | 3 / 20,799 |
| 3-turn session, turn 2 first call | 19,254 / 23,267 (52% from cache) | 3 / 42,512 (95% from cache) |
| 3-turn session, turn 3 first call | 19,254 / 24,911 (53%) | 3 / 44,364 (95%) |

Each call's ~19.3k system-prompt tokens move from the full input price (about $0.04 a call) to the cache-read price.

## Fix

- `crates/agent/src/model/openai.rs`: `OpenAiResponsesModel::completion` uses rig's `with_system_instructions_as_messages()`. The system prompt becomes the first `system` item of `input`, after `tools`, and no request carries a top-level `instructions` field. Reasoning items and tool calls keep their place in `input`, so each request's input is still the start of the next one's.
- `crates/agent/src/test/agent_loop/test_prompt_cache.rs`: regression tests over the serialized request:
  - a tool-calling run (a reasoning item with encrypted content, then a function call) has no `instructions`;
  - the system text is the byte-identical first input item of every request;
  - each request's input begins with the previous request's input byte for byte;
  - sibling sessions send the same `tools` and the same leading system text.
- `crates/agent_inmem/src/outbound/rig_engine/measure_prompt_cache.rs`: the ignored live measurements take a model; `measure_openai_prompt_cache` and `measure_openai_prompt_cache_turns` run them on gpt-6.2-sol.
- `crates/agent/AGENTS.md` and `crates/agent_inmem/AGENTS.md` gain the rule and the new measurement.

<details><summary>Probe script</summary>

```python
import json, os, sys, time, urllib.request, random
KEY = os.environ["OPENAI_API_KEY"]
MODEL = os.environ.get("MODEL", "gpt-6.2-sol")
def call(body):
    body = {"model": MODEL, "max_output_tokens": 64, "reasoning": {"effort": "low"}, "store": False, **body}
    req = urllib.request.Request("https://api.openai.com/v1/responses", data=json.dumps(body).encode(),
        headers={"Authorization": f"Bearer {KEY}", "Content-Type": "application/json"})
    r = json.load(urllib.request.urlopen(req))
    u = r["usage"]; d = u.get("input_tokens_details", {})
    c, w = d.get("cached_tokens", 0), d.get("cache_write_tokens", 0)
    return dict(total=u["input_tokens"], uncached=u["input_tokens"] - c - w, read=c, write=w)

WORDS = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november oscar papa".split()
def filler(n, seed):
    rnd = random.Random(seed); return " ".join(rnd.choice(WORDS) for _ in range(n))
def tools(nonce, n=6, words=700):
    return [{"type": "function", "name": f"tool_{i}", "description": f"{nonce} " + filler(words, f"{nonce}{i}"),
             "parameters": {"type": "object", "properties": {"q": {"type": "string"}}, "required": ["q"]}} for i in range(n)]
def msg(role, text): return {"role": role, "content": text}

exp = sys.argv[1]; nonce = f"n{time.time_ns()}"
hist = [msg("user", f"{nonce} " + filler(3000, nonce + "h") + " Reply hi.")]
more = hist + [msg("assistant", "hi"), msg("user", "Reply hi again.")]
if exp == "tools":   b = dict(tools=tools(nonce), instructions="You are terse.")
elif exp == "instr": b = dict(instructions=f"{nonce} " + filler(4200, nonce + "i"))
elif exp == "both":  b = dict(tools=tools(nonce), instructions=f"{nonce} " + filler(4200, nonce + "i"))
elif exp == "sysmsg":
    b = dict(tools=tools(nonce))

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/12552)._

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/agent_loop/test_prompt_cache.rs`

## Prior art

_not recorded_
