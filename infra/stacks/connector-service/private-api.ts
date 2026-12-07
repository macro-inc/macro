import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import type { Network } from './network';

export function createPrivateApi(_args: {
  network: Network;
  hostname: string;
  tags: Record<string, string>;
}): {
  targetGroup: aws.lb.TargetGroup;
  loadBalancer: aws.lb.LoadBalancer;
  securityGroupId: pulumi.Output<string>;
  endpointServiceName: pulumi.Output<string>;
  ready: pulumi.Resource[];
} {
  throw new Error('private-api.ts: not written yet');
}
