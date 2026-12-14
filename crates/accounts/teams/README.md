# Teams crate

This crate owns team models, persistence ports, service policy, and HTTP adapters.
The team service also produces sanitized lifecycle, invitation, and membership
events for successful team mutations.

## Team event producer

The events below use schema version 1 and are published to the `macro.teams`
Kafka topic. Every record uses the subject team's bare UUID string as its Kafka
key (for example, `3f6f8b0a-6f9f-4a3f-9c3a-2b1e5d4c7a90`, without a `team|`
prefix). The key is not part of the JSON envelope. Events for one team
therefore use the same Kafka partition and retain per-team ordering; ordering
between different teams is unspecified.

| Event name | Emitted after | Metadata |
| --- | --- | --- |
| `team.created` | Team creation and all rollback-capable creation side effects succeed | `team_id`, `name`, `slug`, `owner`, `enterprise`, `paid`, `auto_join_domain` |
| `team.updated` | A team PATCH containing `name` or `slug` is persisted | `team_id`, `actor_user_id`, requested `name`, requested `slug` |
| `team.deleted` | Team deletion succeeds | `team_id`, `actor_user_id`, `member_user_ids` |
| `team.invite_created` | A new invite is persisted; one event is produced per newly invited lowercase email | `team_id`, `invite_id`, `email`, `invited_by`, `team_name` |
| `team.invite_rejected` | The invitee successfully rejects and deletes an invite | `team_id`, `invite_id`, `email`, `actor_user_id` |
| `team.invite_revoked` | An administrator successfully deletes an invite | `team_id`, `invite_id`, `email`, `actor_user_id` |
| `team.member_joined` | An invited, domain-auto-joined, invite-link, or team-agent membership and all rollback-capable side effects succeed | `team_id`, `member_id`, `teammate_ids`, `role`, `join_method` |
| `team.member_removed` | Membership removal and all rollback-capable side effects succeed | `team_id`, `member_id`, `removed_by`, `role` |
| `team.member_role_changed` | Each individual member role update succeeds | `team_id`, `actor_user_id`, `member_id`, `role`, `previous_role` |
| `team.auto_join_domain_toggled` | An explicit auto-join-domain toggle succeeds | `team_id`, `actor_user_id`, `auto_join_domain` |

Roles are lowercase (`member`, `admin`, or `owner`). Optional metadata is
serialized as `null`: the mutable fields on an updated event describe the
requested PATCH, and `null` means that field was omitted. `team_name` is a
best-effort invite-time lookup. `previous_role` is the role in the pre-PATCH
team snapshot when known. `auto_join_domain` is the resulting domain or `null`
when disabled. Team deletion produces one event whose `member_user_ids` lists
the members present before deletion; it does not produce an individual removal
event for every member. For self-service removal, `removed_by` equals
`member_id`.

Account deletion detaches the user from their team through
`TeamService::remove_user_from_all_teams` before the profile is removed. A team
the user owns produces `team.deleted` with the deleted owner as
`actor_user_id`; a team the user belongs to produces `team.member_removed` with
`removed_by` equal to `member_id`.

The automatic domain toggle performed during creation is represented only by
`auto_join_domain` on the created event. The explicit settings operation
produces the toggle event. A role-only PATCH produces role-change events but no
updated event. Role updates are committed in request order: if a later update
fails, earlier successful updates and their events remain committed, while no
event is produced for the failed update.

`teammate_ids` is the sorted, de-duplicated set of other current teammates at
join time (owner plus members, excluding the joining user). It is empty when the
roster could not be loaded or the team has no other members. Consumers must
default a missing field to `[]` so events published before this field existed
still decode.

`join_method` is a tagged union. An accepted invite includes its invite UUID and
the inviter; a domain auto-join is encoded as `{"type":"domain_auto_join"}` and
a join through the team's shareable invite link as `{"type":"invite_link"}`,
and a team agent an admin added as
`{"type":"team_agent","added_by":"macro|admin@example.com"}`.
Consumers should ignore join methods they don't recognize.
A complete invite-accepted membership envelope has this shape:

```json
{
  "event_id": "01998a30-1a2b-7c3d-9e4f-5a6b7c8d9e0f",
  "schema_version": 1,
  "event_type": "team.member_joined",
  "metadata": {
    "team_id": "3f6f8b0a-6f9f-4a3f-9c3a-2b1e5d4c7a90",
    "member_id": "macro|joiner@acme.com",
    "teammate_ids": [
      "macro|admin@example.com",
      "macro|owner@acme.com"
    ],
    "role": "member",
    "join_method": {
      "type": "invite_accepted",
      "invite_id": "0197f776-6e7b-7c69-a251-780ae754d3e4",
      "invited_by": "macro|admin@example.com"
    }
  }
}
```

## Sanitization and excluded flows

Event payloads exclude Stripe subscription IDs, customer IDs, payment state,
and all other billing identifiers. The only billing-derived value is the
`paid: bool` field on creation.

Only the successful mutations in the table produce these events. Billing flows,
including Stripe-webhook subscription and payment-status changes and premium
role revocation or restoration, do not publish them. CRM-setting changes,
read/list operations, invite resends and their `mark_invites_sent` updates, and
notification outcomes also do not publish team events. Best-effort CRM,
contact, and notification work after a committed mutation does not suppress the
corresponding event.

The document storage service consumes `team.member_joined` from `macro.teams`
under the `teammate-dms` consumer group. The consumer lives in the channels
crate and creates a DM between `member_id` and each id in `teammate_ids`; it
does not load a team roster. The webhook Kafka consumer and webhook delivery
pipeline do not consume or deliver these events yet. Each variant declares a
thin public projection (`TeamPublicEvent` in `core/src/events/public.rs`) at
stage Preview: team members, admins only for invites and the auto-join domain,
and a member snapshot for removals and deletion.

## Delivery semantics and compatibility

Publication occurs after the relevant committed mutation and is
fire-and-forget. The API does not wait for Kafka delivery, and a scheduling or
publication failure is logged without rolling back or failing an otherwise
successful request. There is no transaction, outbox, or retry coupling database
persistence to publication. Delivery is therefore at-most-once relative to team
mutations: a committed mutation can have no corresponding event.

Teammate-DM consumption is at-least-once. The consumer commits an offset only
after a successful or permanent result and retries transient failures. A missed
publish can leave a team without DMs until `backfill_teammate_dms` runs.

```bash
just crates/accounts/teams/backfill_teammate_dms_dev
just crates/accounts/teams/backfill_teammate_dms_prod --json
just crates/accounts/teams/backfill_teammate_dms_prod --execute
```

The CLI previews every team's roster by default and counts the distinct
teammate pairs it would check. `--execute` creates missing DMs idempotently
after prompting on stderr with the resolved environment, database host, and
database name. Type `yes` at the prompt, or pass `--execute --yes` for an
approved unattended write. See the [backfill CLI guide](../../../tooling/teammate_dm_backfill/AGENTS.md)
for credentials, output, and exit codes.

Consumers must tolerate unknown `event_type` values and unknown metadata fields
so new event variants and additive fields remain forward compatible. Consumers
should use `schema_version` when interpreting a known event; every event in this
contract currently uses version 1.

Provision the `macro.teams` topic before deploying the producer. The rollout
order is: deploy the Kafka-cluster stack, configure `KAFKA_BROKERS` for the
authentication service (producer) and document storage service (teammate-DM
consumer) in Doppler, then deploy those services. If the producer is deployed
before the topic is available, team mutations still succeed, but events can be
lost under the at-most-once contract.

## Team join notifications

Invite acceptance, invite links, domain auto-join (including after the first
email-code proof), and provisioned agent teammates record an outbox entry
during admission. Team creation installs its initial owner, and removal
compensation restores the original membership. The Kafka lifecycle event and the
one-time email to colleagues who share the auto-join domain have independent
delivery paths.

Membership insertion precedes billing, role, and channel work. After those
steps succeed, admission stages a held notification before ending any personal
Stripe plan. A staging or personal-plan failure uses the existing admission
compensation. The final idempotent confirmation makes the notification
eligible after all required admission steps succeed. A lost confirmation
reply can mean the row already became ready, so the request retries the same
UUID and keeps the admitted membership. The relay parks unconfirmed rows
after a day for investigation. Later Stripe changes cannot release them.
A crash before staging leaves the existing provisional membership gap.
Each database transaction completes before a provider call.

The membership holds the admission UUID until the matching confirmation.
Only then can it count toward shared support or join an existing support
channel. Confirmation and rollback reacquire the team billing guard and
check the admission UUID so neither can affect a later rejoin. A lock
timeout retries once. If both attempts fail, the admission stays pending
and requires reconciliation. Removal clears access in the same transaction
and compensation preserves the original admission state. Changes to the
agent flag also update existing shared channel memberships.

The agent notification marks successful team admission, the same boundary
as `team.member_joined`. The separate computer purchase can subsequently
take the agent off the team. The admission notification still reaches the
administrators so they can see the brief grant of access.

A ready admission remains queued after the joiner leaves. The relay resolves
the team's current owners and admins, excludes the joiner, and passes the stable
admission UUID to notification ingress, which applies the recipient's
preferences and deduplicates the inbox item on retry. Transport is
at-least-once, so a retry can enqueue the same UUID again. A rejoin gets a new
UUID. The producer resolves current role eligibility and checks its lease
before enqueueing to SQS.
See the [authentication service rollout](../../../services/authentication_service/README.md#team-join-notification-rollout).
