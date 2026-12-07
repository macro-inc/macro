// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';

export function createAuditLog(_args: {
  tags: Record<string, string>;
  kmsKeyArn: pulumi.Input<string>;
}): { logGroup: aws.cloudwatch.LogGroup } {
  throw new Error('audit.ts: not written yet');
}
