# Connector: mass revocation

End every stored vendor grant after a compromise: stop all decrypts, replace
the vendor OAuth client secrets, end the grants at each vendor, and have users
connect again. Each step is per environment (`dev` or `prod`); prod needs the
approver's go-ahead before step 1. The on-call engineer runs it.

## When to use

- Vendor tokens, the vault key's use, or the vendor client secrets in
  `connector/<stack>/provider/<id>` are known or likely to be exposed (a leaked
  task role session, a database dump outside the account, a secret in a log).
- Only a pause is needed, with the cause unknown: use the
  [KMS grant cut](connector-kms-grant-cut.md) alone and decide afterwards.

## 1. Stop every decrypt

Run the **Cut** section of the [KMS grant cut](connector-kms-grant-cut.md) for
the environment, and its **Verify**. Every stored credential is now unusable to
everyone, the service included. Expected: the KMS errors monitor pages and the
`connector-key-change-<stack>` alarm fires.

Don't ask users to disconnect yet: a disconnect during the cut deletes the row
without revoking upstream.

## 2. Rotate the vendor client secrets, app by app

For each provider in `PROVIDER_SECRET_IDS` (`infra/stacks/connector-service/secrets.ts`)
whose secret is filled:

1. In the vendor's developer console, create a new client secret (or a new
   OAuth client where the vendor can't rotate) and disable the old one.
2. Write the new value. The JSON shape is in
   `crates/connector/connector/outbound/src/secrets.rs` (module docs); put the
   new client in `current` and leave the compromised one out of `retired`.
   Signed in with `ConnectorBreakGlass` (the only reader besides the task
   role), with the value on stdin, never in argv or a file:

   ```sh
   STACK=dev   # or prod
   PROVIDER=linear
   export AWS_REGION=us-east-1
   # Paste {"providers":{"<id>":{"clients":{"current":{"id":"…","secret":"…","auth":"post"}}}}}, then Ctrl-D.
   aws secretsmanager put-secret-value --secret-id "connector/$STACK/provider/$PROVIDER" --secret-string file:///dev/stdin
   ```

3. Verify the version moved, without printing the value:

   ```sh
   aws secretsmanager describe-secret --secret-id "connector/$STACK/provider/$PROVIDER" \
     --query 'VersionIdsToStages' --output json
   ```

The service re-reads its secrets every 5 minutes (`DEFAULT_TTL`,
`secrets.rs:67`); `aws ecs update-service --cluster cloud-storage-cluster-$STACK
--service <service> --force-new-deployment` makes it immediate (the service name:
`aws ecs list-services --cluster cloud-storage-cluster-$STACK --output text | grep connector-service-$STACK`).

Undo: the previous version stays in Secrets Manager as `AWSPREVIOUS` until the
next put. Only undo for a secret that turns out not to be exposed:
`aws secretsmanager update-secret-version-stage --secret-id … --version-stage AWSCURRENT --move-to-version-id <previous id> --remove-from-version-id <current id>`.

## 3. End the grants at each vendor

There is no per-app revoke script in the repo yet (`connector_cli` has none),
and revoking grant by grant would need the vault open again. Per app, in the
vendor's console:

- If the vendor can revoke every token issued to the client, do that.
- Otherwise delete the old OAuth client (or app). That ends every grant it
  issued at vendors that tie grants to the client; register the new one in
  step 2's secret.
- Where neither ends existing grants, note the provider: its tokens stay valid
  upstream until they expire. Tell the approver which.

Record each provider and what was done in the incident notes.

## 4. Restore decrypts and have users reconnect

Once every exposed grant is dead upstream, run the grant cut's **Restore** for
the environment so new grants can be sealed again. Then:

- Old grants fail their next refresh or call as revoked: the service marks
  each connection `NeedsReauth` and tells Macro, so users are asked to
  reconnect as they use them.
- For providers whose grants could not be ended upstream (step 3), users must
  disconnect and reconnect to get a grant from the new client; tell them in
  product (the support message is the approver's call).

## Verify

- Dashboard "Connector service": "Failed and revoked refreshes by provider"
  shows revocations for the rotated providers, then new connects ("Connect
  steps") succeed with `outcome:ok`.
- Per provider, a test account connects and one proxied call answers.
- For each provider step 3 ended, a connection made before the incident now
  answers `needs_reauth` (the dashboard's "Calls refused" graph).

## Undo

Steps 2 and 3 can't be undone: grants ended at a vendor are gone, and users
reconnect. Step 1 is undone by the grant cut's **Restore**.
