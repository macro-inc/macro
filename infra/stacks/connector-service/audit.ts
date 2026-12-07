// The audit trail's own log group: `connector.audit` events, routed here by
// the task's FireLens router (`service.ts`) besides going to Datadog. Kept a
// year, encrypted with the audit key, which admits CloudWatch Logs only for
// this group (`keys.ts`).
import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';
import { auditLogGroupName } from './keys';

/** How long audit events stay in the account. */
export const AUDIT_RETENTION_DAYS = 365;

export function createAuditLog(args: {
  tags: Record<string, string>;
  kmsKeyArn: pulumi.Input<string>;
}): { logGroup: aws.cloudwatch.LogGroup } {
  const logGroup = new aws.cloudwatch.LogGroup(
    'connector-audit-log',
    {
      name: auditLogGroupName(stack),
      retentionInDays: AUDIT_RETENTION_DAYS,
      kmsKeyId: args.kmsKeyArn,
      deletionProtectionEnabled: true,
      tags: args.tags,
    },
    // An audit trail outlives a stack mistake.
    { protect: true, retainOnDelete: true }
  );
  return { logGroup };
}
