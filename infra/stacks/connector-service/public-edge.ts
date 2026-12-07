import type * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import type { Network } from './network';

export function createPublicEdge(_args: {
  network: Network;
  hostnames: string[];
  tags: Record<string, string>;
}): {
  targetGroup: aws.lb.TargetGroup;
  loadBalancer: aws.lb.LoadBalancer;
  securityGroupId: pulumi.Output<string>;
  ready: pulumi.Resource[];
} {
  throw new Error('public-edge.ts: not written yet');
}
