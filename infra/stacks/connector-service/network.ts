import type * as pulumi from '@pulumi/pulumi';

export type Network = {
  vpcId: pulumi.Output<string>;
  publicSubnetIds: pulumi.Output<string>[];
  privateSubnetIds: pulumi.Output<string>[];
  natPublicIps: pulumi.Output<string>[];
  endpointSecurityGroupId: pulumi.Output<string>;
  ready: pulumi.Resource[];
};

export function createNetwork(_args: {
  name: string;
  region: string;
  cidrPrefix: string;
  accountId: pulumi.Input<string>;
  tags: Record<string, string>;
}): Network {
  throw new Error('network.ts: not written yet');
}
