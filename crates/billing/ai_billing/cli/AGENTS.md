# ai_billing_cli

The `ai-billing grant-credits` operator command books prepaid credit through
the billing family's credit grant service.

## Usage

- Pass `--env <dev|prod>` before the subcommand. Configure AWS credentials
  for the selected deployment. The CLI reads its database URL from Secrets
  Manager and verifies TLS against the pinned us-east-1 RDS CA bundle.
  Prod accepts only allowlisted IPs. Run from an allowlisted host or use a
  tunnel that preserves the RDS hostname for certificate verification.
- Run without `--execute` first to preview the credit and get a grant ID.
  Repeat with `--execute --grant-id <id>` and confirm. Use `--yes` for an
  unattended write. Reuse the same grant ID on retries.
- Pass `--user 'macro|user@example.com'`, an amount in customer cents, and the
  reason. Use the billing ID rather than the `macro_user` UUID. Credit funds
  paid usage beyond the allowance at the overage markup
  (`AI_USAGE_OVERAGE_MARKUP_PERCENT`). At 25%, $15 of credit covers $12 of
  usage. Credit leaves the allowance unchanged. Free plans are hard-capped
  and cannot receive grants. Production writes require explicit operator
  permission.
- Use `--json` for one result document. Its `status` is `dry_run`, `booked` or
  `already_booked`. Refusing confirmation exits 3.

The confirmation shows the resolved payer, and that payer receives the approved
grant. A retry using an ID recorded for a different payer fails and leaves
both balances intact.

## Checks

- `cargo test -p ai_billing_cli`
- `cargo test -p ai_billing_core -p ai_billing_inbound -p ai_billing_outbound credit_grant` (`SQLX_OFFLINE` unset).
