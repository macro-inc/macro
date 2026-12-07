// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';

export function createKeys(_args: {
  tags: Record<string, string>;
  taskRoleArn: pulumi.Input<string>;
}): {
  vaultKey: aws.kms.Key;
  tokenKey: aws.kms.Key;
  databaseKey: aws.kms.Key;
  auditKey: aws.kms.Key;
  secretsKey: aws.kms.Key;
  tokenPublicKeys: pulumi.Output<{ kid: string; pem: string }[]>;
} {
  throw new Error('keys.ts: not written yet');
}
