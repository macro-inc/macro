# rig-core 0.41.0, with content-free Gemini parse-failure logs

In the published 0.41.0, a successful Gemini response that fails to parse is
logged at error level with the whole response body and serde's message, and a
streamed event that fails to parse with the event's data. All three carry the
model's answer (translations, drafts, summaries, user content), and serde's
message quotes strings from it too, so they reach the service logs for every
one-shot and streamed Gemini call.

This copy logs those failures through one function,
`providers::gemini::log_unparseable_response`, which records only the HTTP
status, the body's length in bytes, serde's error kind, and the line and column
where parsing stopped. The returned `CompletionError::JsonError` is unchanged.
The sites are `generateContent` (`gemini/completion.rs`), both Interactions API
calls (`gemini/interactions_api/mod.rs`) and the `streamGenerateContent` event
parser (`gemini/streaming.rs`).

Nothing else differs from the published crate: only `Cargo.toml`, `LICENSE`
and `src/` are copied. `agent_loop`'s
`an_unparseable_gemini_answer_is_logged_without_its_content` fails without the
patch.

On a rig bump, copy the new release here and reapply the patch, or drop this
copy if the release no longer logs response content.
