# email_reply_writer

## What it is

Mail's Draft reply, the part that needs a model: writes the reply a person
would send to the last message of one of their threads. Hosted by the agent
harness, which holds the model credentials, the plan check and AI usage
metering; the email service reads the thread and saves the draft
(`crates/email/src/domain/draft_reply.rs`).

## How it works

- `POST /email_reply/draft` (internal only, acting user = the inbox's owner)
  takes the thread's newest messages, oldest first, and the model the person
  chose for this kind of draft (`model`, absent for the free model).
- `ReplyWriterService::choose`: the chosen model while it is in the host's
  catalog and the person is on a paid plan, billed (`AiFeature::EmailDraftReply`,
  admitted before the call, 402 on a used-up allowance); otherwise the free
  model, recorded but never billed (`EmailDraftReplyFree`). A plan that can't
  be read counts as free: a draft is never billed without knowing the plan
  includes the model.
- One tool-free completion with `src/domain/prompt.md`; the answer is trimmed
  of a code fence or subject line, and an empty one is a refusal (422,
  `model_refused`).

## Boundaries

- Depends on: `agent` (completion), `ai_billing` (admission), `ai_usage`.
- Used by: `services/agent_harness_service`, which composes the catalog from
  `chat::domain::models` and the plan from AI billing's entitlements.

## Checks

- `cargo test -p email_reply_writer`

## Gotchas

- The request and response JSON are copied by the email service's harness
  client (`services/email_service/src/outbound/harness_reply_writer.rs`);
  change both together.
- Never log a model error's text or the thread: both can quote the mail.
