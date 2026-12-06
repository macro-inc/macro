# Standalone Connect bootstrap

Connect runs at `https://connect.dev.macro.com` on its own ALB and ECS cluster.
The service serves `/health`, `/v1/catalog`, and all other routes at the host
root. It applies its own SQLx migrations at startup. Nothing in Macro's
gateway, deploy pipeline, or shared security groups is changed.

## Local

From the repository root, in `nix develop`, start PostgreSQL 17, the mock
vendors and the API:

```sh
just connect-local up
```

It prints Connect's base URL and a local-only customer key whose redirect
origin is `http://localhost:3000` ([testing](../testing.md#local-stack)).
Check `/health` and `/v1/catalog` on it. The wrapping key and database
password are fixed development values; do not use this stack for real grants.
Ctrl-C stops it. Ports are picked free unless `CONNECT_PORT` is set.

## Dev AWS stack

Prerequisites: `PULUMI_ACCESS_TOKEN`, AWS credentials for the target account,
Docker, Bun, and Pulumi. The AWS identity must be allowed to read the existing
VPC and manage the standalone resources and DNS in Route 53 zone
`Z0766278GIHB3CVV9CIL`. The human supplies the existing VPC id and public
and private subnet ids; Connect creates its own security groups.

From `infra`, install dependencies and select `dev`:

```sh
bun install --frozen-lockfile
pulumi stack select dev --create
pulumi config set vpcId <existing-vpc-id>
pulumi config set --path 'publicSubnetIds[0]' <public-subnet-id-1>
pulumi config set --path 'publicSubnetIds[1]' <public-subnet-id-2>
pulumi config set --path 'privateSubnetIds[0]' <private-subnet-id-1>
pulumi config set --path 'privateSubnetIds[1]' <private-subnet-id-2>
```

Add more subnet ids if needed. For each live `own_app` entry, the human sets
its credentials in encrypted config; no own-app credentials are required for
the current live catalog:

```sh
pulumi config set --secret --path 'ownAppCredentials.<app-id>.clientId' <client-id>
pulumi config set --secret --path 'ownAppCredentials.<app-id>.clientSecret' <client-secret>
```

This first deploy is by hand. After it, CI deploys every green commit on `main`
([runbook](prod.md#how-prod-gets-deployed)):

```sh
pulumi preview --stack dev
pulumi up --stack dev
```

Pulumi builds the API image from the repository root, creates the database
with a Pulumi-generated password (kept in stack state; RDS does not rotate it,
so the stored `DATABASE_URL` stays valid), and writes `APP_SECRETS_JSON` to its own Secrets
Manager secret for ECS injection. Connect reads no runtime Doppler project.
After the deploy succeeds, check:

```sh
curl --fail https://connect.dev.macro.com/health
curl --fail https://connect.dev.macro.com/v1/catalog
```

The `prod` stack uses PostgreSQL 17 on `db.t4g.small`, 14-day backups, RDS
deletion protection, and Pulumi protection. Its public hostname is deliberately
unset until the product owner chooses it; set `publicHost` before previewing
production.

## Customers

Deployed customers come from encrypted `customers` Pulumi config, which the
API seeds at startup. Mint a key offline as `ck_<uuid v7>_<43 base64url
chars>` (32 random bytes), keep it in Doppler, and add
`{ "name", "key", "origins" }` to the stack's `customers` array; changing
`origins` and redeploying updates the customer. Removing an entry does not stop
its key: revoke it in a migration (`customer_api_keys.revoked_at`).

Every other customer is provisioned at runtime through the operator API, with
an operator key: `POST /v1/operator/customers` returns the customer and its
first key once. Mint an operator key with `connect_api mint-operator-key`, keep
the key with the operator, and add its sha256 to the stack's secret
`operatorKeyHashes` list. The operator API and `/admin` also need a second
factor: `connect_api mint-totp-secret | pulumi config set --secret
adminTotpSecret`, with the secret kept by the operator; every operator request
carries its current code in `x-connect-operator-otp`. Customers then manage their own keys at
`/v1/account/keys`.

## Verify

Run the live integration checks against dev with a customer key whose redirect
origins include `http://localhost:3000`:

```sh
CONNECT_IT_CUSTOMER_KEY=<customer-key> connect/tooling/integration.sh dev
```

The runner follows each live app's authorization URL and checks that the vendor
accepts the request up to the consent or sign-in page. It does not complete
consent. For the local Compose stack, run
`connect/tooling/integration.sh local`; the script creates
a temporary customer and stops its own Compose project afterward.

## The old dev host

Dev moved from `connect-dev.macro.com` to `connect.dev.macro.com` on 2026-11-05.
The old host keeps serving as an alias (`legacyHost`): same ALB, same certificate,
no redirect, because vendors call its callback and fetch its CIMD document.

Apps in `legacyCallbackApps` keep sending the old callback. That list is Slack:
its Marketplace review is filed, and the customer apps people installed were
created from a manifest naming the old callback. Figma, Vercel, and Dialpad are
filed with the old callback too; when one goes live, add its id to the list until
its console has the new one.

To retire the old host: Macro's dev config moved, `legacyCallbackApps` empty,
then drop `legacyHost`. That last step needs care: `-alias` and `-cert-dns`
stay on the old name while it's set, so removing it renames them onto records
`-host-alias` and `-cert-dns-connect.dev.macro.com` hold. Delete those two first
in one deploy, then point the originals.
