# model_emulator

A scripted stand-in for the Gemini API, so a test decides what the model says
and which tools it calls; no model is ever called. It serves the two
GenerateContent calls the agent's Gemini client makes, in-process
(`ModelEmulator::start()`, then a rig `gemini::Client` with
`.base_url(emulator.base_url())`), as `cargo run -p model_emulator`, or as a
local stack's `model_emulator` sidecar when there is no real Gemini key.

## How it works

- A request belongs to the script its last user message names with
  `[[script:<name>]]`; the model turns after it pick the reply (the first
  request gets reply one, the one carrying its tool results reply two, ...).
  No script, an unknown one, one past its last reply, or no tools offered
  (titles, summaries) is answered `OK.`.
- `{{name}}` in a reply is replaced by the last match of the script's capture
  `name` against the request text: how a scripted `ExecuteCode` call copies
  the turn id out of the prompt.
- Control API: `PUT`/`DELETE /_emulator/scripts/{name}` (e.g.
  `{"replies":[{"calls":[{"name":"<tool>","args":{}}]},{"text":"Done."}]}`),
  `GET /_emulator/requests?script=<name>` (the last 500, with each reply), and
  `DELETE /_emulator/requests`. Read a tool's exact name and schema from
  `tools` in a logged request.
- A local `agent_harness_service` points at it with
  `OVERRIDE_GOOGLE_GENERATIVE_AI_API_URL=<base>` and any API key value; a
  local stack sets this itself. A new local user is on the free plan, whose
  only model is Gemini, so local sessions hit the emulator.
- A reply with `"stream": {"chunks": N, "interval_ms": M}` streams its text
  as N events M ms apart (tool calls ride the last), like a model typing;
  without it a stream is one event.
- Not emulated: token counting, safety blocks, errors and rate limits,
  other providers; requests over 2 MB are refused.

## Gotchas

- Scripts are shared by everything that talks to one emulator: name a script
  after the test that owns it.
- A tool call must use the name the request declares (`mcp__…`); the emulator
  doesn't check it, and the agent answers an unknown tool with an error result,
  not a failure.
- The emulator never reads the API key. Never give it a real one, and never
  point a deployed service at it.
