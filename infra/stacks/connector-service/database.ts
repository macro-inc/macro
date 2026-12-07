// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';

export function createDatabase(_args: {
  tags: Record<string, string>;
  vpcId: pulumi.Input<string>;
  subnetIds: pulumi.Input<string>[];
  clientSecurityGroupIds: pulumi.Input<string>[];
  kmsKeyArn: pulumi.Input<string>;
}): {
  instance: aws.rds.Instance;
  url: pulumi.Output<string>;
  ready: pulumi.Resource[];
} {
  throw new Error('database.ts: not written yet');
}
