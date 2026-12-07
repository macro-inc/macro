// AWS Backup on top of RDS's own automated backups (PITR, `database.ts`): a
// daily snapshot of the connector database, copied to a vault in the
// disaster-recovery region under a key of that region. The stored
// credentials in it open with the vault key's replica there (`keys.ts`).
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { CLOUD_TRAIL_SNS_TOPIC_ARN, stack } from '../../packages/shared';
import { keyAdministrators } from './iam';
import { DELETION_WINDOW_DAYS, DURABLE, REPLICA_REGION } from './keys';

/** Daily, at 05:00 UTC: after RDS's 03:00-04:00 backup window. */
export const BACKUP_SCHEDULE = 'cron(0 5 * * ? *)';
/** How long each daily snapshot is kept, here and in the copy region. */
export const BACKUP_RETENTION_DAYS = 35;
export const COPY_RETENTION_DAYS = 35;

export function backupVaultName(stackName: string): string {
  return `connector-${stackName}`;
}

export function createBackups(args: {
  tags: Record<string, string>;
  databaseArn: pulumi.Input<string>;
  kmsKeyArn: pulumi.Input<string>;
}): void {
  const { tags } = args;
  const name = backupVaultName(stack);
  const { accountRootArn } = keyAdministrators();

  // RDS snapshots stay under the database key; the vault's key covers
  // what AWS Backup itself encrypts.
  const vault = new aws.backup.Vault(
    'connector-backup-vault',
    { name, kmsKeyArn: args.kmsKeyArn, tags },
    DURABLE
  );

  // A copy is re-encrypted under the destination vault's key, which must be
  // in that region.
  const copyKey = new aws.kms.Key(
    'connector-backup-copy-key',
    {
      region: REPLICA_REGION,
      description: `connector-service backup copies (${stack})`,
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      enableKeyRotation: true,
      policy: aws.iam.getPolicyDocumentOutput({
        statements: [
          {
            sid: 'EnableIamPolicies',
            effect: 'Allow',
            principals: [{ type: 'AWS', identifiers: [accountRootArn] }],
            actions: ['kms:*'],
            resources: ['*'],
          },
        ],
      }).json,
      tags,
    },
    DURABLE
  );
  new aws.kms.Alias('connector-backup-copy-key-alias', {
    region: REPLICA_REGION,
    name: `alias/connector-backup-${stack}`,
    targetKeyId: copyKey.keyId,
  });
  const copyVault = new aws.backup.Vault(
    'connector-backup-copy-vault',
    { region: REPLICA_REGION, name, kmsKeyArn: copyKey.arn, tags },
    DURABLE
  );

  const role = new aws.iam.Role('connector-backup-role', {
    name: `connector-service-backup-${stack}`,
    description: 'AWS Backup for the connector database',
    assumeRolePolicy: aws.iam.assumeRolePolicyForPrincipal({
      Service: 'backup.amazonaws.com',
    }),
    tags,
  });
  for (const [suffix, policy] of [
    ['backup', 'AWSBackupServiceRolePolicyForBackup'],
    ['restore', 'AWSBackupServiceRolePolicyForRestores'],
  ]) {
    new aws.iam.RolePolicyAttachment(`connector-backup-role-${suffix}`, {
      role: role.name,
      policyArn: `arn:aws:iam::aws:policy/service-role/${policy}`,
    });
  }

  const plan = new aws.backup.Plan('connector-backup-plan', {
    name,
    rules: [
      {
        ruleName: 'daily',
        targetVaultName: vault.name,
        schedule: BACKUP_SCHEDULE,
        startWindow: 60,
        completionWindow: 360,
        lifecycle: { deleteAfter: BACKUP_RETENTION_DAYS },
        copyActions: [
          {
            destinationVaultArn: copyVault.arn,
            lifecycle: { deleteAfter: COPY_RETENTION_DAYS },
          },
        ],
        recoveryPointTags: tags,
      },
    ],
    tags,
  });
  new aws.backup.Selection('connector-backup-selection', {
    name,
    planId: plan.id,
    iamRoleArn: role.arn,
    resources: [args.databaseArn],
  });

  // A failed backup or copy pages like the service's other alarms.
  const failures = new aws.cloudwatch.EventRule('connector-backup-failed', {
    name: `connector-backup-failed-${stack}`,
    description: 'A connector database backup or its copy failed',
    eventPattern: pulumi.jsonStringify({
      source: ['aws.backup'],
      'detail-type': ['Backup Job State Change', 'Copy Job State Change'],
      detail: {
        state: ['FAILED', 'ABORTED', 'EXPIRED'],
        resourceArn: [args.databaseArn],
      },
    }),
    tags,
  });
  new aws.cloudwatch.MetricAlarm('connector-backup-failed-alarm', {
    name: `connector-backup-failed-${stack}`,
    alarmDescription: `[${stack.toUpperCase()}] A connector database backup or its ${REPLICA_REGION} copy failed.`,
    namespace: 'AWS/Events',
    metricName: 'TriggeredRules',
    dimensions: { RuleName: failures.name },
    statistic: 'Sum',
    period: 300,
    evaluationPeriods: 1,
    threshold: 0,
    comparisonOperator: 'GreaterThanThreshold',
    treatMissingData: 'notBreaching',
    alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
    tags,
  });
}
