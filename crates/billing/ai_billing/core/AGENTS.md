# ai_billing_core

The domain: models, ports and services. No I/O. Family guide: [`ai_billing`](../AGENTS.md).

## Map

- `admission`: Shared, snapshot-based admission for user-owned AI work.
- `credit_grant`: Credits granted by an operator, e.g.
- `financial`: Durable credit-first funding.
- `invite_reward`: The reward for bringing someone to Macro: an inviter or referrer earns AI for each person who joins their team…
- `ledger`: The settlement arithmetic, kept pure so the repository can run it inside its row lock and the service can run…
- `models`: Plans, billing periods, settings, and the API-facing snapshot.
- `period`: Prospective usage-policy activation.
- `plan_change`: Usage resets for verified paid-plan changes.
- `policy`: Prospective public-rate policy; legacy arithmetic stays in `models` and `ledger`.
- `ports`: Ports: what the billing service needs from the outside world, and what it offers inbound adapters.
- `pricing`: The numbers GTM owns and the conversions between provider cost and customer money that every billing path shar…
- `service`: The billing service: the gate, the summary, settings, credit purchases, and settlement.
- `sweep`: The periodic reconciliation sweep: settles every payer whose settlement nobody asked for.
- `team_seats`: Team membership facts billing reads to resolve payers and seats.
