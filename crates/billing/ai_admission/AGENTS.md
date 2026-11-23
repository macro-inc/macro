# ai_admission

## What it is

AI billing: the admission port (`AiAdmissionService`) that gates user-owned AI
work, its public errors (`AiAdmissionError`, `DenyReason`) and their HTTP
contract. Split out of `ai_billing` so crates that only admit AI work, such
as `jev_classifier`, need not compile billing, teams and Stripe.

## Scope

- Owns: the port, `DisabledAiAdmissionService`, the error codes and messages,
  and, with the default-on `http` feature, `IntoResponse` for
  `AiAdmissionError` (402 for denials, 503 when billing can't validate).
- Not here: the billing-backed implementation, `BillingAdmissionService` →
  `crates/billing/ai_billing`.

## Boundaries

- Depends on: `ai_usage_core` (for `AiFeature`), `macro_user_id`.
- Used by: `ai_billing` (re-exports everything at its old paths), `jev_classifier`.
- Pure cores use `default-features = false`; they must not enable or forward
  `http`. Legacy facades and HTTP adapters explicitly enable `http` because
  the workspace dependency disables inherited defaults. The error type and
  HTTP implementation stay in this crate.

## Gotchas

- Error codes and messages are a public API contract; the tests in
  `src/http/test.rs` pin them.

## Checks

- `cargo test -p ai_admission --no-default-features`: pure error and port contracts.
- `cargo test -p ai_admission`: legacy default HTTP status, body and trait contract.
- Check the package independently under both feature selections; workspace
  feature unification does not prove that HTTP is optional.
