# ai_billing_cli

Operator CLI (`ai-billing`) whose `grant-credits` adds prepaid AI credit to
the account that pays for a user, e.g. to refund usage. The use case lives in
`crates/billing/ai_billing` (`domain/credit_grant.rs`); this binary only parses
arguments and prints.

## Gotchas

- Credit is in customer cents and funds only usage beyond a paid plan's
  allowance, at the overage markup (`AI_USAGE_OVERAGE_MARKUP_PERCENT`): $15
  of credit covers $12 of usage at a 25% markup. It doesn't reset the
  allowance, and free users are refused (they are hard-capped).
- `--user` takes the billing id `macro|<email>`, not the `macro_user` UUID.
- Run without `--execute` first, then repeat the same command with
  `--execute --grant-id <printed id>`.
- Writing to prod needs explicit permission. The prod database accepts only
  allowlisted IPs; tunnel through an allowlisted machine.

## Checks

- `cargo test -p ai_billing_core -p ai_billing_inbound -p ai_billing_outbound credit_grant` (`SQLX_OFFLINE` unset).
