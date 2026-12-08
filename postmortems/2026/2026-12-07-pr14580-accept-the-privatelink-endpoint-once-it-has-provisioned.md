---
pr: 14580
title: "fix(openbao): accept the PrivateLink endpoint once it has provisioned"
date: 2026-12-07
area: "openbao"
crates:
  - "infra"
paths:
  - "infra/stacks/openbao/vault.ts"
  - "postmortems/2026/2026-12-07-pr14580-accept-the-privatelink-endpoint-once-it-has-provisioned.md"
severity: internal
source: written
---

# fix(openbao): accept the PrivateLink endpoint once it has provisioned

[#14580](https://github.com/macro-inc/macro/pull/14580), merged 2026-12-07.

## Symptom

The first `pulumi up` of the dev account vault hung on
`aws:ec2:VpcEndpointConnectionAccepter`: the main account's endpoint stayed in
`pendingAcceptance` and the accepter kept polling.

## Root cause

The accepter sent `AcceptVpcEndpointConnections` 8 seconds after the consumer
endpoint was created. The endpoint already read `pendingAcceptance`, but AWS was
still provisioning it and returned the accept as an unsuccessful item. The
accepter ignores unsuccessful items and waits for `available`, which never
comes.

## Fix

`vault.ts` reads the endpoint's state before the accepter runs. A new endpoint
(`pendingAcceptance`) gets two minutes to provision before the accept; an
accepted one gets no wait, so later deploys are not slowed. The stuck dev
connection was accepted by hand.

## How it was found

CloudTrail for the OpenBao account showed the accept's response with the
"still provisioning" unsuccessful item, followed by only describe calls.

## Prevention

No automated test: the race needs a real endpoint. The wait sits next to the
accepter with a comment that says why.

## Prior art

None found.
