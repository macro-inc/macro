# Security policy

## Scope

Reports about code in this repository are in scope, in particular:

- **The connector service** (`services/connector_service`, `crates/connector/`,
  `infra/stacks/connector-service/`): the service that holds users' connections
  to third-party apps, its hosted connect and OAuth pages, and its private API.
- **The Macro app**: the web, desktop and mobile clients (`apps/`) and the
  backend services and libraries they talk to (`services/`, `crates/`).

Out of scope: findings that need a compromised device or account, social
engineering, denial of service by volume, reports from automated scanners
without a working proof of concept, and third-party services we only integrate
with (report those to their vendor).

## Reporting a vulnerability

Report it privately through GitHub: open the repository's **Security** tab and
choose **Report a vulnerability** (GitHub private vulnerability reporting). You
can also email security@macro.com.

Please don't open a public issue, pull request or discussion about it. Include
what is affected, steps to reproduce, and the impact you see. Test only against
your own accounts and data; never access or change other users' data.

## What to expect

- We acknowledge your report within **3 business days**.
- We keep you updated while we investigate and fix it, and tell you when the fix
  ships.
- We ask that you give us reasonable time to fix the issue before disclosing it.
