import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';

export function createSecurityGroups(_args: {
  vpcId: pulumi.Input<string>;
  tags: Record<string, string>;
}): { task: aws.ec2.SecurityGroup; migration: aws.ec2.SecurityGroup } {
  throw new Error('service.ts: not written yet');
}

export function createService(_args: Record<string, unknown>): void {
  throw new Error('service.ts: not written yet');
}
