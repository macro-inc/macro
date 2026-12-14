# email_reply_writer

## What it is

Mail's Draft reply, the part that needs a model: writes the reply a person
would send to the last message of one of their threads. Hosted by the agent
harness, which holds the model credentials, the plan check and AI usage
metering; the email service reads the thread and saves the draft
(`crates/email/email/core/src/draft_reply.rs`). Layers: core, inbound, outbound.

## How it works

- `POST /email_reply/draft` (internal only, acting user = the inbox's owner)
  takes the thread's newest messages, oldest first, and the model the person
  chose for this kind of draft (`model`, absent for the free model). Optional
  `instruction` guides the reply; `current_draft` rewrites the composer’s latest
  text. The email service returns rewrites without persisting them; the mounted
  web composer applies and saves them in place. Older writers ignore these fields.
- `ReplyWriterService::choose`: the chosen model while it is in the host's
  catalog and the person is on a paid plan, billed (`AiFeature::EmailDraftReply`,
  admitted before the call, 402 on a used-up allowance); otherwise the free
  model, recorded but never billed (`EmailDraftReplyFree`). A plan that can't
  be read counts as free: a draft is never billed without knowing the plan
  includes the model.
- One tool-free completion with `core/src/prompt.md`; incomplete answers fail.
  Complete answers lose code fences or subject lines; an empty answer is a
  refusal (422, `model_refused`).

## Boundaries

- Depends on: `agent_loop` (completion, outbound), `ai_billing_core` (admission), `ai_usage_core`.
- Used by: `services/agent_harness_service`, which composes the catalog from
  `ai_chat_core::models` and the plan from AI billing's entitlements.

## Checks

- `just rust-test -p email_reply_writer_core -p email_reply_writer_inbound -p email_reply_writer_outbound`

## Gotchas

- The request and response JSON are copied by the email service's harness
  client (`services/email_service/src/outbound/draft_reply.rs`);
  change both together.
- Never log a model error's text or the thread: both can quote the mail.
  The model call runs inside `genai_telemetry::withhold_content`, so its
  GenAI spans carry no prompt or reply either; keep any new model call in it.
- A write, from the plan check through the model's reply, has
  `MODEL_DEADLINE` (25 s), under the email service's 30 s wait,
  so a reply it gave up on is never written, and billed, afterwards. Change
  the two together.
