// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';

export function createRoles(_args: {
  tags: Record<string, string>;
  dopplerSyncSecretArn: pulumi.Input<string>;
}): {
  taskRole: aws.iam.Role;
  executionRole: aws.iam.Role;
  migrationRole: aws.iam.Role;
  boundaryPolicyArn: pulumi.Output<string>;
} {
  throw new Error('iam.ts: not written yet');
}

export function grantTaskAccess(_args: {
  tags: Record<string, string>;
  taskRole: aws.iam.Role;
  vaultKeyArn: pulumi.Input<string>;
  tokenKeyArn: pulumi.Input<string>;
  secretsKeyArn: pulumi.Input<string>;
  secretArns: pulumi.Output<string>[];
  auditLogGroupArn: pulumi.Input<string>;
}): void {
  throw new Error('iam.ts: not written yet');
}
