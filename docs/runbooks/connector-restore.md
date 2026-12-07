# Connector: restore the database from backup

Bring the connector database (`connector-<stack>`, RDS Postgres 16 in the
connector VPC) back from a point in time or a backup into a new instance, put
the service on it, and check a connection. What is backed up
(`infra/stacks/connector-service/database.ts`, `backup.ts`):

- RDS automated backups, point-in-time recovery for 14 days, encrypted under
  `alias/connector-db-<stack>`.
- AWS Backup, daily at 05:00 UTC, kept 35 days, in vault `connector-<stack>`,
  copied to the vault of the same name in `us-west-2` under
  `alias/connector-backup-<stack>` there. A failed backup or copy fires the
  stack's `connector-backup-failed-<stack>` alarm.

The database holds connections with their credentials sealed under the vault
key, connect sessions, the event outbox and the audit log. A restore doesn't
touch the vault key: sealed values open again as long as the key policy lets
the task role use it.

## When to use

- Data loss or corruption in the connector database (a bad migration, a bad
  manual change, a lost instance).
- Rehearsal on dev before any user, and after any change to `database.ts` or
  `backup.ts`.

A restore in prod needs the approver's go-ahead. The on-call engineer runs it.

## What a restore loses

Everything after the restore point:

- Connections made since are gone. Macro's index of a user's connections still
  lists them, and the connector answers `not_found`; those users connect again.
- Vendors that rotate the refresh token on every refresh have already
  invalidated the older one the restored row holds: those connections fail
  their next refresh as revoked, are marked `NeedsReauth`, and their users
  reconnect.
- Undelivered or newer events in the outbox, and audit rows after the point.

## Restore into a new instance

```sh
STACK=dev   # or prod
export AWS_REGION=us-east-1
NEW="connector-$STACK-restore-$(date -u +%Y%m%d%H%M)"
SG=$(aws ec2 describe-security-groups --filters "Name=group-name,Values=connector-$STACK-db" --query 'SecurityGroups[0].GroupId' --output text)
COMMON=(--db-subnet-group-name "connector-$STACK-db" --vpc-security-group-ids "$SG"
  --db-parameter-group-name "connector-$STACK-db" --db-instance-class db.t4g.medium
  --multi-az --no-publicly-accessible --deletion-protection --copy-tags-to-snapshot
  --enable-cloudwatch-logs-exports postgresql upgrade)
```

Pick one source:

- **Point in time** (the last 14 days), from the live instance:

  ```sh
  aws rds restore-db-instance-to-point-in-time --source-db-instance-identifier "connector-$STACK" \
    --target-db-instance-identifier "$NEW" --restore-time 2026-12-06T10:00:00Z "${COMMON[@]}"
  # or --use-latest-restorable-time instead of --restore-time
  ```

  If the instance itself is gone, use its retained automated backups
  (`aws rds describe-db-instance-automated-backups --db-instance-identifier connector-$STACK`)
  with `--source-db-instance-automated-backups-arn` in place of the source identifier.

- **An AWS Backup recovery point** (daily, 35 days):

  ```sh
  aws backup list-recovery-points-by-backup-vault --backup-vault-name "connector-$STACK" \
    --query 'RecoveryPoints[].{arn: RecoveryPointArn, at: CreationDate, status: Status}' --output table
  aws rds restore-db-instance-from-db-snapshot --db-snapshot-identifier <recovery point ARN> \
    --db-instance-identifier "$NEW" "${COMMON[@]}"
  ```

- **The `us-west-2` copy**, when `us-east-1`'s backups are gone but the region
  works: copy it back into `us-east-1` under the database key, then restore
  that snapshot as above.

  ```sh
  aws backup list-recovery-points-by-backup-vault --backup-vault-name "connector-$STACK" --region us-west-2 \
    --query 'RecoveryPoints[].{arn: RecoveryPointArn, at: CreationDate}' --output table
  aws rds copy-db-snapshot --source-region us-west-2 \
    --source-db-snapshot-identifier <recovery point ARN in us-west-2> \
    --target-db-snapshot-identifier "$NEW-copy" --kms-key-id "alias/connector-db-$STACK"
  aws rds wait db-snapshot-available --db-snapshot-identifier "$NEW-copy"
  aws rds restore-db-instance-from-db-snapshot --db-snapshot-identifier "$NEW-copy" \
    --db-instance-identifier "$NEW" "${COMMON[@]}"
  ```

  Running the service in `us-west-2` itself is not built: there is no stack or
  VPC there, and each sealed credential names the `us-east-1` key ARN
  (`crates/connector/connector/outbound/src/vault.rs`, the layout in `KmsVault`'s
  docs), so opening one there would need the replica's ARN substituted.

Then, for every source:

```sh
aws rds wait db-instance-available --db-instance-identifier "$NEW"
# Performance Insights, as the stack sets it.
aws rds modify-db-instance --db-instance-identifier "$NEW" --apply-immediately \
  --enable-performance-insights --performance-insights-kms-key-id "alias/connector-db-$STACK" \
  --performance-insights-retention-period 7 --backup-retention-period 14
```

The restored instance keeps the source's master password, so the
`CONNECTOR_DATABASE_URL` the service reads works once the name matches.

## Point the service at it

The service reads one URL from Doppler (`connector-service`, config `dev` or
`prd`), which the stack writes from the instance's endpoint; the endpoint is
derived from the instance identifier. Swap the identifiers, so the URL (and
the stack) name the restored instance:

```sh
OLD="connector-$STACK-replaced-$(date -u +%Y%m%d%H%M)"
aws rds modify-db-instance --db-instance-identifier "connector-$STACK" --new-db-instance-identifier "$OLD" --apply-immediately
aws rds wait db-instance-available --db-instance-identifier "$OLD"
aws rds modify-db-instance --db-instance-identifier "$NEW" --new-db-instance-identifier "connector-$STACK" --apply-immediately
aws rds wait db-instance-available --db-instance-identifier "connector-$STACK"

SERVICE=$(aws ecs list-services --cluster "cloud-storage-cluster-$STACK" --output text --query 'serviceArns[]' | tr '\t' '\n' | grep "/connector-service-$STACK")
aws ecs update-service --cluster "cloud-storage-cluster-$STACK" --service "$SERVICE" --force-new-deployment
```

Between the first rename and the new tasks, the service can't reach a
database: private API calls and the hosted pages answer 503. In a rehearsal on
dev, do it at a quiet hour.

## Re-point the stack's state at the restored instance

Do this before any `pulumi preview --refresh`, `pulumi refresh` or deploy. The
stack's `connector-db` resource (`aws:rds/instance:Instance`) is tracked by the
instance's resource ID (`db-…`), not its identifier, so after the swap the
state still names the replaced instance (`$OLD`). A refresh would then follow
`$OLD`, and a `pulumi up` would try to rename it back to `connector-<stack>` (or,
once it is deleted, create a new empty database) and rewrite
`CONNECTOR_DATABASE_URL`. Never run either until the state is moved.

From `infra/stacks/connector-service` inside `nix develop`:

```sh
URN=$(pulumi stack --stack "macro-inc/$STACK" --show-urns | grep -o "urn:pulumi:[^ ]*aws:rds/instance:Instance::connector-db")
pulumi state unprotect --stack "macro-inc/$STACK" --yes "$URN"
pulumi state delete --stack "macro-inc/$STACK" --yes "$URN"
pulumi import --stack "macro-inc/$STACK" --yes --protect --generate-code=false \
  aws:rds/instance:Instance connector-db "connector-$STACK"
pulumi preview --stack "macro-inc/$STACK" --diff
```

The preview must show no replace of `connector-db` and no change to the
`CONNECTOR_DATABASE_URL` Doppler secret (the endpoint is the same name). An
in-place update of `connector-db` for settings the restore didn't carry (the
password input, which import can't read back, or monitoring settings) is
expected: apply it through the normal deploy, never by hand. The AWS Backup
selection names the instance by ARN, which follows the identifier, so backups
continue on the restored instance.

## Check one connection

- The migration task the next deploy runs is a no-op on a restored database
  with every migration applied; a database restored from before a migration
  gets it then.
- In the Macro app for the environment, as an internal test user with a
  connected app: the connections list shows it, and one tool call through it
  answers. In Datadog APM, its `connector.call` span ends `outcome:answered`,
  and the dashboard's "Vault KMS errors" stays at zero (the sealed value
  opened).

## Undo

Until the replaced instance is deleted, the swap reverses: rename
`connector-<stack>` to a spare name, rename `$OLD` back to `connector-<stack>`,
force a new deployment, and move the state again exactly as in "Re-point the
stack's state" (unprotect, delete, import `connector-<stack>`), since the state
now tracks the restored instance's resource ID. Once satisfied, keep `$OLD` stopped for a week, then
take a final snapshot and delete it (deletion protection must be turned off
first; prod needs the approver's OK).

## Database alerts

- **Connector database CPU**: Performance Insights (key `connector-db-<stack>`)
  shows the top query; refresh rounds (`connector.refresh_due`) and event
  delivery rounds run every minute and every 5 seconds on each task, so a slow
  query there repeats. The instance class is a constant in `database.ts`
  (the same in both stacks): resize through a stack change.
- **Connector database free storage** (pages): storage autoscaling grows the
  disk at 10% free, up to `MAX_ALLOCATED_STORAGE_GB` (`database.ts`), at most
  every 6 hours. Under 5% free means it reached the cap or can't keep up. Raise
  the cap in `database.ts` and deploy; in an emergency, `aws rds
  modify-db-instance --db-instance-identifier connector-<stack>
  --allocated-storage <GB> --apply-immediately` and put the same number in code.
  Nothing purges the outbox, session or audit rows yet
  (`crates/connector/connector/outbound/AGENTS.md`): they are the likely growth.
