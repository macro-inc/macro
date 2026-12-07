// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as pulumi from '@pulumi/pulumi';

export function createBackups(_args: {
  tags: Record<string, string>;
  databaseArn: pulumi.Input<string>;
  kmsKeyArn: pulumi.Input<string>;
}): void {
  throw new Error('backup.ts: not written yet');
}
