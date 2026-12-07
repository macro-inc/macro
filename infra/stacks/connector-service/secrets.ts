// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as pulumi from '@pulumi/pulumi';

export function createProviderSecrets(_args: {
  tags: Record<string, string>;
  kmsKeyArn: pulumi.Input<string>;
  readerRoleArns: pulumi.Input<string>[];
}): { secretArns: pulumi.Output<string>[] } {
  throw new Error('secrets.ts: not written yet');
}
