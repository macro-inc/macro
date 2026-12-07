# Connector: cut and restore Macro's token signing

Stop all of Macro's traffic to the connector service by taking `kms:Sign` on
the token key (`alias/connector-token-<stack>`) away from its two signers,
agent_harness_service and document_storage_service, and give it back. Every
private API call carries a connector token they sign with this key
(`crates/connector/connector_token/src/lib.rs`); the service trusts only its
public half. How the trust works: [threat model](../architecture/connector-threat-model.md#the-harness-and-dss-mint-trust).

## When to use

- A signer (the harness or DSS, or their task roles) is suspected compromised:
  either can mint a token for any user.
- Macro is misusing the connector at scale (a runaway agent across many users)
  and the per-user limits aren't enough.
- Rehearsal on dev, before any user.

Prod needs the approver's go-ahead. The on-call engineer runs it.

## What the cut does

- `AllowMacroSigners` (`infra/stacks/connector-service/keys.ts:184`) is the only
  statement allowing `kms:Sign`; `DenySignToOthers` refuses everyone else, and
  the key has no statement delegating to IAM. Removing it makes every `Sign`
  from the two roles `AccessDenied`.
- Tokens already minted live at most 300 seconds (`MAX_LIFETIME_SECS`,
  `crates/connector/connector_token/src/claims.rs:11`), so within 5 minutes no
  Macro call reaches the connector: agents' tool calls to connected apps, the
  connections list and new connects all fail in Macro. The callers log `the
  bearer token could not be minted` (`crates/connector/connector_client/src/lib.rs`).
- The signers call `Sign` with the key id in their
  `CONNECTOR_TOKEN_KMS_KEY_ID` (`KmsSigner`,
  `crates/integrations/connectors/outbound/src/connector_tokens/kms.rs`) and
  cache each token until a minute before it expires. A refused `Sign` shows as
  a `connector_token.kms_sign` span with `kms.outcome = failed`.
- The connector itself keeps running: the hosted pages, token refreshes and
  events delivery go on. No credential is touched.
- What fires: the stack's `connector-key-change-<stack>` CloudWatch alarm on
  `PutKeyPolicy` (expected, again on the restore). The connector's own
  monitors stay quiet; Macro's callers' error rates rise.

## Pulumi or break-glass

As for the vault key ([grant cut](connector-kms-grant-cut.md#pulumi-or-break-glass)):
the policy is the stack's (`tokenKeyStatements` in `keys.ts`); change it
through a reviewed deploy when there is time, with the break-glass commands
below in an emergency. A deploy leaves the hand edit in place unless it
changes the token key's policy in code; hold merges that touch `keys.ts`.

## Cut

Signed in with the `ConnectorBreakGlass` permission set:

```sh
STACK=dev   # or prod
export AWS_REGION=us-east-1
KEY=$(aws kms describe-key --key-id "alias/connector-token-$STACK" --query KeyMetadata.KeyId --output text)
mkdir -p ~/connector-token-cut && cd ~/connector-token-cut

aws kms get-key-policy --key-id "$KEY" --policy-name default --query Policy --output text > "token-$STACK.json"
jq '.Statement |= map(select(.Sid != "AllowMacroSigners"))' "token-$STACK.json" > "token-$STACK-cut.json"
aws kms put-key-policy --key-id "$KEY" --policy-name default --policy "file://token-$STACK-cut.json"
```

The token key is single-Region: there is no replica to cut.

The policy names the two roles by the ARNs their stacks exported when the
connector stack last deployed. If either role is replaced (its stack recreates
it, even under the same name), its `Sign` is refused as if cut until the
connector stack is deployed again: redeploy it right after any change that
replaces `agent-harness-service-role-<stack>` or `cloud-storage-service-role-<stack>`.

To cut one signer only, edit `token-$STACK.json` by hand instead: remove that
role's ARN from `AllowMacroSigners`' `Principal.AWS` (and leave
`DenySignToOthers` as it is), then `put-key-policy` it.

## Verify

```sh
aws kms get-key-policy --key-id "$KEY" --policy-name default --query Policy --output text | jq '[.Statement[].Sid]'

aws cloudtrail lookup-events --max-results 50 \
  --lookup-attributes AttributeKey=EventName,AttributeValue=Sign \
  --query 'Events[].CloudTrailEvent' --output text \
  | jq -r 'select(.errorCode != null) | [.eventTime, .errorCode, .userIdentity.arn] | @tsv'
```

In Datadog: logs `"the bearer token could not be minted"` from
`service:agent-harness-service` and `service:cloud-storage-service`, and after
5 minutes no `trace.http.server.request.hits` for `service:connector-service`
outside the public pages (the dashboard's "Private API requests and errors by
route").

## Restore

```sh
aws kms put-key-policy --key-id "$KEY" --policy-name default --policy "file://token-$STACK.json"
```

Verify: the policy lists `AllowMacroSigners` again; private API requests
return on the dashboard within a minute; the mint errors stop. If the saved
file is lost, `pulumi refresh` then `pulumi up` of the stack writes the policy
from `keys.ts`. Delete `~/connector-token-cut` once restored.
