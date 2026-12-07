# Connector: cut and restore the vault key grant

Stop the connector service from opening or sealing any stored credential by
removing its task role from the vault key's policy, and put it back. The vault
key (`alias/connector-vault-<stack>`, multi-Region with a `us-west-2` replica)
seals every vendor token the service holds
(`crates/connector/connector/outbound/src/vault.rs`). How the boundary works:
[threat model](../architecture/connector-threat-model.md).

## When to use

- A credential exposure is suspected and every use of stored tokens must stop
  now, before the cause is known. If vendor client secrets or tokens are known
  to be out, follow [mass revocation](connector-mass-revocation.md), whose first
  step is this cut.
- Rehearsal on dev, before any user and after any change to `keys.ts`.

The cut needs the approver's go-ahead in prod. The on-call engineer runs it.

## What the cut does

- The policy statement `AllowConnectorTaskUse` (`infra/stacks/connector-service/keys.ts:116`)
  is the only one that lets anyone use the key: `DenyDataPlaneToOthers` refuses
  every other principal, and the key has no statement delegating to IAM, so the
  task role's own IAM policy (`SealAndOpenCredentials`) grants nothing without
  it. Removing it stops every `kms:Decrypt` and `kms:GenerateDataKey`.
- Proxied calls answer `unavailable` (503): KMS refusing the key or the
  caller (access denied, key disabled or gone) reads as KMS being down, not
  as a credential that can never open (`open_error` in
  `crates/connector/connector/outbound/src/vault.rs`). The rows are **not**
  marked `needs_reauth` and Macro isn't told, so after the restore every
  connection works again without a reconnect. Only a value KMS refuses as a
  ciphertext (damaged, or sealed for another connection) marks its row.
- New connects fail with `unavailable` (503): a new grant can't be sealed.
  Token refreshes stop, so access tokens expire meanwhile; they refresh again
  after the restore. A vendor whose refresh tokens lapse unused may need those
  users to reconnect after a long cut.
- A user who disconnects during the cut has the row deleted **without** an
  upstream revoke (the revoke needs the decrypted token,
  `crates/connector/connector/core/src/service/lifecycle.rs:53-85`).
- What fires: `[PROD] Connector vault KMS errors` pages (expected), and the
  stack's `connector-key-change-<stack>` CloudWatch alarm on `PutKeyPolicy`
  (expected; it fires again on the restore). Tell whoever is on call before
  you start.

## Pulumi or break-glass

Key policies belong to the stack (`vaultKeyStatements` in `keys.ts`). When
there is time for a reviewed change, make the cut in code and deploy it. In
an emergency, use the break-glass commands below: only the deploy identity and
the `ConnectorBreakGlass` permission set may call `PutKeyPolicy`
(`DenyPolicyAndGrantChangesToOthers`, `keys.ts:89`).

The deploy runs `pulumi up` without a refresh, so a later deploy leaves a hand
edit in place unless it changes the key's policy in code. Hold merges that
touch `infra/stacks/connector-service/keys.ts` until the policy is restored.
To see the drift (from `infra/stacks/connector-service`, inside `nix develop`):
`pulumi preview --refresh --stack macro-inc/<stack>`.

## Cut

Signed in with the `ConnectorBreakGlass` permission set:

```sh
STACK=dev   # or prod
export AWS_REGION=us-east-1
KEY=$(aws kms describe-key --key-id "alias/connector-vault-$STACK" --query KeyMetadata.KeyId --output text)
mkdir -p ~/connector-kms-cut && cd ~/connector-kms-cut

# Keep the current policies: the restore puts these back byte for byte.
aws kms get-key-policy --key-id "$KEY" --policy-name default --query Policy --output text > "vault-$STACK-primary.json"
aws kms get-key-policy --key-id "$KEY" --policy-name default --query Policy --output text --region us-west-2 > "vault-$STACK-replica.json"

# The same policies without the task role's statement.
for where in primary replica; do
  jq '.Statement |= map(select(.Sid != "AllowConnectorTaskUse"))' "vault-$STACK-$where.json" > "vault-$STACK-$where-cut.json"
done

aws kms put-key-policy --key-id "$KEY" --policy-name default --policy "file://vault-$STACK-primary-cut.json"
aws kms put-key-policy --key-id "$KEY" --policy-name default --policy "file://vault-$STACK-replica-cut.json" --region us-west-2
```

The replica has the same key ID (`mrk-…`) and its own policy; cut both, or a
caller in `us-west-2` could still decrypt.

## Verify

```sh
# Neither policy lists the statement any more.
aws kms get-key-policy --key-id "$KEY" --policy-name default --query Policy --output text | jq '[.Statement[].Sid]'
aws kms get-key-policy --key-id "$KEY" --policy-name default --query Policy --output text --region us-west-2 | jq '[.Statement[].Sid]'

# The task role's calls are refused (CloudTrail lags a few minutes).
aws cloudtrail lookup-events --max-results 50 \
  --lookup-attributes AttributeKey=ResourceName,AttributeValue="$(aws kms describe-key --key-id "$KEY" --query KeyMetadata.Arn --output text)" \
  --query 'Events[].CloudTrailEvent' --output text \
  | jq -r 'select(.errorCode != null) | [.eventTime, .eventName, .errorCode, .userIdentity.arn] | @tsv'
```

In Datadog, the "Vault KMS errors by retryable" graph on the Connector service
dashboard shows `retryable:false`, and `connector.call` spans end with
`outcome:unavailable`; no connection's status changes.

## Restore

```sh
aws kms put-key-policy --key-id "$KEY" --policy-name default --policy "file://vault-$STACK-primary.json"
aws kms put-key-policy --key-id "$KEY" --policy-name default --policy "file://vault-$STACK-replica.json" --region us-west-2
```

Verify: both policies list `AllowConnectorTaskUse` again; the KMS errors graph
drops to zero within a minute; `connector.call` spans end `answered` again. If
the saved files are lost, `pulumi up` of the stack after `pulumi refresh`
writes the policy from `keys.ts` (the deploy identity may change it). Delete
`~/connector-kms-cut` once restored.

## KMS errors alert

`Connector vault KMS errors` fires on any vault KMS failure
(`sealing a credential failed`, `a sealed credential didn't open`). Its
`retryable` tag splits the causes:

- `retryable:true`: KMS throttling or an outage. Calls answer 503 and succeed
  on retry. Check the account's KMS request quota (Service Quotas, "Cryptographic
  operations (symmetric) request rate") and the AWS Health dashboard.
- `retryable:false`: a refusal. Someone changed the key policy, the task role,
  its permissions boundary or the key's state: the stack's key-change and
  role-change alarms say when, and CloudTrail says who. If nobody ran this
  runbook, treat it as an incident: restore from the saved policy or with
  `pulumi up`, then find out who changed it.
- A few `retryable:false` with no policy change: individual sealed values that
  don't open (tampered, or another connection's). Find the `connection_id` in
  the log line; that user reconnects.
