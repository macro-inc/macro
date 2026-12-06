# Connect prod

Prod is `https://connect.macro.com`, stack `macro-inc/macro-connect/prod`. It
has been up since 2026-11-04, on Eric's explicit go, with no users: Macro's prod
doesn't have the key yet (see "Turn it on for Macro"). Macro's prod config already
points at this host (`CONNECT_API_URL` in Macro's `service_urls.ts`).

Non-secret config is in `infra/stacks/macro-connect/Pulumi.prod.yaml`. It shares Macro's VPC and
subnets with dev, as Macro's own `infra/packages/vpc` does.

## How prod gets deployed

CI does it (Eric, 2026-11-05: keep dev and prod in sync, through CI, until there's
a release cadence). When CI goes green on `main`, `.github/workflows/deploy.yml`
runs `infra/stacks/macro-connect/deploy.sh` on dev, then on prod, from the same commit. Each one logs
the preview, applies it, and fails unless the new task is serving and `/health`
and `/v1/catalog` answer. A failure on dev never reaches prod. One deploy runs at
a time; a commit waiting behind it gives way to a newer one. A commit that changes
nothing in the images or the infra is a no-op.

Don't deploy code by hand: merge it. A red Deploy run means prod is behind, so fix
it first. Eric's go is still required for "Turn it on for Macro" below.

### What CI can't deploy

`macro-connect-ci-<stack>` (`infra/stacks/macro-connect/index.ts`) only assumes from `main`. It can roll
out images, task definitions, ECS services, the runtime secret, log retention,
inline policies on the stack's roles, the stack's own CloudWatch alarms
(`macro-connect-<stack>-*`: create, change, delete), and settings on the stack's
own ALB, target group, listeners, database, and autoscaling. Creating or deleting
any of those but alarms, security groups, DNS, certificates, KMS keys, log metric
filters, the alert topic, the health check, new roles, and the CI role itself
are read only to it, on purpose: changing those fails the run, usually on dev.

To land one, merge it, then deploy that commit by hand to dev and prod, previewing
each and reading the preview. Stop if it replaces or deletes the database, the ALB,
or the KMS key. Then re-run the failed Deploy run, which should no-op.

```sh
pulumi stack history --stack macro-inc/dev   # wait out anything in progress
pulumi preview --diff --stack macro-inc/macro-connect/dev
pulumi up --stack macro-inc/macro-connect/dev
```

The workflow's Pulumi login is the `PULUMI_ACCESS_TOKEN` repo secret, copied from
Doppler `connect/dev`. AWS comes from GitHub's OIDC provider, with no stored keys.

## Already done

Every live own app has `connect.macro.com` and the dev callbacks, except that
Slack has no `connect.dev.macro.com` yet (see the bootstrap runbook). Checked on
2026-11-04: Slack, Google, GitHub, Linear,
Notion, Atlassian, Dropbox. Prod reuses these apps and their credentials.

Datadog has no app of ours: each org's admin allowlists the callback of the host
they use. Nobody has added `connect.macro.com` to any org yet, and Macro's own
US5 org needs it before Macro's users connect Datadog on prod.

## Rebuilding the stack

Done once; kept in case the stack is ever rebuilt. From `infra`, on a detached worktree at the commit being shipped. Secrets are
piped, never printed.

```sh
bun install --frozen-lockfile
pulumi stack select macro-inc/macro-connect/prod --create

# Own-app credentials: same apps as dev. App ids come from dev's config.
for app in $(pulumi config get ownAppCredentials -s macro-inc/macro-connect/dev | jq -r 'keys[]'); do
  for field in clientId clientSecret; do
    pulumi config get --path "ownAppCredentials.$app.$field" -s macro-inc/macro-connect/dev |
      pulumi config set --secret --path "ownAppCredentials.$app.$field" -s macro-inc/macro-connect/prod
  done
done
```

Mint Macro's prod key as `ck_<uuid>_<43 base64url chars>` and store it in
Doppler `connect/prd` as `CONNECT_MACRO_PRD_CUSTOMER_KEY`. Then set the customer
without putting the key on a command line:

```sh
doppler secrets get CONNECT_MACRO_PRD_CUSTOMER_KEY -p connect -c prd --plain |
  jq -Rc '[{name: "Macro", key: ., origins: ["https://document-cognition.macro.com"]}]' |
  pulumi config set --secret customers -s macro-inc/macro-connect/prod
```

```sh
pulumi preview --stack macro-inc/macro-connect/prod
pulumi up --stack macro-inc/macro-connect/prod
```

The stack creates its own database, KMS key, ALB, certificate, and DNS record.
The database and ALB have deletion protection.

## Check

```sh
curl --fail https://connect.macro.com/health
curl --fail https://connect.macro.com/v1/catalog
```

`/`, `/privacy`, and `/terms` should answer too: Google's verification reads
them on this domain.

## Turn it on for Macro

Not done. Eric's go on 2026-11-04 covered the infra only.

1. Copy the key to Doppler `agent-harness-service/prd` as
   `CONNECT_CUSTOMER_KEY`. It's Macro's prod config, so it's part of the go.
2. Macro's next prod deploy picks it up. Macro needs macro#9500 and macro#9496
   merged first, or flagged users lose apps.
3. Flagged users only, through PostHog flag `macro-connect`. It stays on the
   Experimental Features cohort; [don't edit it](../decisions.md). With the flag
   off nobody's path changes. A flagged user loses whatever Connect lacks.
4. Connect one app as a flagged user and call a read tool. A
   `invalid_redirect_url` means the customer's `origins` is wrong: fix it in
   config and redeploy, since the API seeds customers at startup.

## Rolling a user back

Taking a user off the `macro-connect` flag is the rollback, and the flag is
Eric's. Macro reads it per user and caches the answer for 60 seconds, so the
next request after that goes to Pipedream. Pipedream connections the user
never reconnected through Connect come back as they were: Macro hid and
refused them, and deleted nothing. An app they did reconnect stays on Connect,
because reconnecting overwrote Macro's row and deleted the Pipedream grant.

The rehearsal, on Macro dev, with a user who has a Pipedream connection and
that user's API key in `MACRO_E2E_API_KEY`:

1. Flag off: `bun connect/tooling/macro-e2e.ts --expect pipedream` passes for the
   Pipedream apps.
2. Eric adds the user to the flag. After a minute `--route-only` prints
   `ROUTE connect` and 0 Pipedream connections.
3. Eric removes the user. After a minute step 1 passes again, same apps.

Not run yet (2026-11-12): it needs the flag flipped twice.

## Limits that survive the deploy

- Google consents work only for the client's test users, 100 at most, until
  [verification](../../submissions/google.md) passes. Add each flagged user in
  GCP Audience.
- GitHub grants see `macro-inc` repos only once an org owner approves the app.
- Apps still `pending` stay on nobody's list; see [catalog](../catalog.md).

## Grants that die on a clock

Some vendors end a grant a fixed time after consent, however often it
refreshes. Connect can't see the consent time (a re-consent keeps the
connection's `createdAt`), so the live check's grants are listed here with the
date to re-consent by. A dead one fails the scheduled live check and restarts
M3's clock ([roadmap](../roadmap.md)).

| App | Lifetime | Live check grants (dev Macro, prod Connect Check) consented | Re-consent by |
| --- | --- | --- | --- |
| `datadog`, `datadog_us5` | about 14 days, doesn't roll ([datadog](../../submissions/datadog.md)) | all four 2026-12-01 16:02-16:04Z | 2026-12-12 |
| `stripe` | about 14 days, doesn't roll: prod's 2026-11-16 13:35Z grant refreshed every 6 h, then got `invalid_grant` at its first refresh after 2026-11-30 13:35Z | dev 2026-11-30 17:01Z, prod 2026-11-30 16:59Z | 2026-12-11 |

Re-consent three days early: mint a connect session for `macro|connect@macro.com`
on each customer, open it in Connect's browser, pick Limited access, authorize.
`datadog` asks the site first: pick US1 (its live check grants are US1;
`datadog_us5` holds the US5 ones). The DCR client stays the same. Then run the live check for those apps
(`connect_integration --live --app datadog --app datadog_us5`) on both
deployments and update this row: consent time and the date 11 days later.
Stripe's consent: sign in with Google as connect@, pick the account "New
business", then the "New business" under Sandboxes (never the live one), Read.

Exa's consent, to replace a grant its token endpoint killed (it has no fixed
lifetime): `auth.exa.ai` puts every sign-in, Google and email alike, behind an
invisible Turnstile that fails in Connect's browser ("Please complete the
verification challenge"). Open the connect session, let the login page load,
then Tod's `solveCaptcha` with `{"kind": "turnstile", "url":
"https://auth.exa.ai/", "siteKey": "0x4AAAAAADSpJWQOnICEKAwx", "react":
"onVerify", "tab": "auth.exa.ai"}`: it reads the widget's action
(`auth_signin`) and cData from the page and hands the token to its React
`onVerify`. Click Continue with Google straight after (the token lasts five
minutes), then Authorize on team "connect macro's Personal". A try that fails
leaves the old grant alone: the connection is only replaced at the callback.
Last done on dev 2026-12-03 09:42Z.

## Alerts

Each stack has five CloudWatch alarms (`infra/stacks/macro-connect/alerts.ts`), and each one mails
`connect@macro.com` through the SNS topic `macro-connect-<stack>-alerts` when
it fires and when it clears:

| Alarm | Fires when | Look at |
| --- | --- | --- |
| `macro-connect-<stack>-5xx-rate` | 5xx above 1% of requests over 10 minutes (the ALB's own 5xx included) | the log group `/ecs/macro-connect-<stack>` |
| `macro-connect-<stack>-refresh-failures` | more than 5% of token refreshes failed in an hour, counted from the `grant refresh ok` and `grant refresh failed` log lines | the same log group, `grant refresh failed`: `reason=invalid_grant` is the vendor ending a grant, `reason=error` is Connect failing |
| `macro-connect-<stack>-refresh-unavailable` | a vendor failed (5xx, timeout) grant refreshes in each of the last 6 hours: `grant refresh unavailable`, which the sweep retries every minute and never counts as a failure | the same log group, `grant refresh unavailable`, by `app_id`; then the vendor's status page |
| `macro-connect-<stack>-refresh-unavailable-broad` | more than 600 `grant refresh unavailable` lines in an hour, about ten grants stuck at once: a broad outage, or Connect unable to reach vendors | the same log group, `grant refresh unavailable`: one app or all of them |
| `macro-connect-<stack>-health-down` | Route 53's check of `https://<host>/health` failed for 2 minutes | `curl https://<host>/health`, then the ECS service's events |

The mail is verified on AWS before anyone acts on it: `aws cloudwatch
describe-alarms --alarm-names <name>` shows the state and the reason. A new
SNS mail subscription stays pending until its confirmation link is opened
once. The alarms are not something CI can create or change (see "What CI
can't deploy").

To prove they fire, on dev only: `pulumi config set drill503 true`, `pulumi
up`, wait for the health and 5xx mails, then `pulumi config rm drill503` and
`pulumi up`. The switch makes the listener answer 503 to everything, so dev is
down while it's on; the program refuses it on any other stack.

Restoring the database, and rehearsing it: [restore.md](restore.md).
