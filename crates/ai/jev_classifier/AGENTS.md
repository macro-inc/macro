# jev_classifier

Metered yes/no classification of arbitrary JSON against a list of questions,
backed by a System One decision model (TypeSafe's Jev or Cloudflare Workers AI's
Clef Flash). Callers decide what to ask: scheduled-action triggers, cognition's
named decisions, Auto mode's Chat-or-Code pick, session retitling, thread reply
routing and the memory privacy judge. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p jev_classifier_core -p jev_classifier_outbound --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- `decide_in_batches` (`batches` feature) is the one way to ask more than 32
  questions: parallel requests of at most 32 under one deadline, answers in
  question order, a late or failed request losing only its own questions.
  Never chunk questions in a caller.
- `decide_batch` (`batches` + `decisions`) admits and meters each request of 32
  through the `DecisionService`, up to 256 questions; cognition serves it as
  `POST /decisions/batch`.
- `classify` records usage even when the answer count doesn't match the
  question count: the call was billed. Don't skip metering on a validation
  failure path.
- System One models have no prompt cache, so every input token reports as
  uncached.
- Cloudflare wraps answers in `{"result": ...}`; TypeSafe returns them bare.
