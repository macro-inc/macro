# FusionAuth Instance Stack

This pulumi stack contains everything you need to be able to setup a "macro compliant" fusionauth instance.

Supports easy setup for local development.

The local FusionAuth container runs with `init: true` to reap orphaned health-check
processes. Recreate existing FusionAuth containers to apply this setting; restarting
them does not update their configuration. Keep their database and config volumes.

# Prerequisites

The following are required tools you need to have setup ahead of time:

`docker` and `docker-compose`
`pulumi`
`aws-cli`
`just`

# Usage
**Important** do not use `macro-inc/` prefix when you make your fusionauth-instance local stack. This is meant to be stored on __your__ pulumi account only (local to you) not on the organization.

## Deploy Local Fusionauth Instance

Make sure you've already created your main **.env** file in the root of the repo via `just get_environment`.

Run `just setup` to setup the local fusionauth instance and get everything ready to be run.

Important Keys:

```
username: admin@macro.com
password: macroIsGreat!
api-key: bf69486b-4733-4954-a44e-2e1b5f2c8a91
```

## Sign-in validation error message

`update-theme-message.ts` sets `[IdentityProviderValidationException]` to
neutral sign-in recovery guidance. Because FusionAuth uses this key for any
unexpected identity-provider or sign-up webhook failure (not only connected
additional inboxes), the copy leads with retrying or choosing Continue with
email and mentions additional inboxes only conditionally. It replaces or adds
this one single-line entry, preserving the rest of `defaultMessages`.
Authentication and reconciliation are unchanged.

FusionAuth rejects any save of a theme that lacks a message key or page
template its version requires, which happens to a theme copied before an
upgrade. The updater therefore also adds whatever the theme lacks, unchanged
from FusionAuth's built-in theme, in the same PATCH; the preview lists each
key and template it would add. Existing entries and templates are never
modified.
The updater and Pulumi configuration share the theme IDs in `theme-ids.ts`.
Before applying, save any existing value of this entry for rollback.

```sh
# From this directory; uses the stack's existing Pulumi host and API key.
bun update-theme-message.ts dev          # read-only preview (or use prod)
bun update-theme-message.ts dev --apply  # only after authorization
```

Merging or deploying this stack does **not** apply the copy. Run the updater
separately for the authorized environment. A JSON Patch `test` prevents a stale
read from overwriting another message or template edit; preview again after a conflict.
For rollback, restore the prior value of this property in the theme editor,
or remove it if it was previously inherited.

## Hidden magic link

`hide-theme-magic-link.ts` removes "Login with a magic link" from the hosted
sign-in page by passing `passwordlessEnabled=false` to `alternativeLogins` in
the theme's OAuth authorize template, as FusionAuth's register page already
does. That page has nowhere to enter the code our passwordless email sends.
Keep the application's `passwordlessConfigurationEnabled` on: Macro's email-code
sign-in calls `/api/passwordless/start`, which FusionAuth refuses (400
`[disabled]applicationId`) for an application with passwordless disabled.

It shares `theme-api.ts` with the message updater, so it also adds missing keys
and templates and guards the edit with a JSON Patch `test`. It refuses to edit a
template that renders the link any other way.

```sh
bun hide-theme-magic-link.ts dev          # read-only preview (or use prod)
bun hide-theme-magic-link.ts dev --apply  # only after authorization
```

For rollback, change `passwordlessEnabled=false` back to
`passwordlessEnabled=passwordlessEnabled` in the theme editor's OAuth authorize
template.

Use Biome from `nix develop` to match infrastructure CI.

## Microsoft email verification

The Microsoft reconcile lambda requires a signature-verified ID token with an
email matching UserInfo when supplied, the email used for account linking. Work and school
accounts must carry a positive `xms_edov` claim. Consumer accounts may omit it,
so absence is accepted only when the signed token has Microsoft's exact
consumer tenant ID and issuer. Explicit false, null, or malformed claim values
remain rejected, including for consumers. Email suffixes and guest `idp` claims
do not qualify an account for the exception.

Microsoft's [domain-owner verification policy](https://learn.microsoft.com/en-us/entra/identity-platform/reference-breaking-changes#omission-of-email-claims-with-an-unverified-domain-owner)
considers MSA email verified; its [consumer discovery document](https://login.microsoftonline.com/consumers/v2.0/.well-known/openid-configuration)
defines the issuer. FusionAuth [only passes signature-verified ID tokens to the lambda](https://fusionauth.io/docs/lambdas/reconcile/openid-connect-response-reconcile).
The provider must retain issuer discovery and `emailVerifiedClaim: xms_edov`.

# TODO
- [ ] configure idps
- [ ] sync prod with pulumi stack
