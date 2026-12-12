import { beforeAll, describe, expect, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';

const resources: pulumi.runtime.MockResourceArgs[] = [];

beforeAll(async () => {
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        return {
          id: `${args.name}-id`,
          state: { ...args.inputs, arn: `arn:mock:${args.name}` },
        };
      },
      call(args) {
        return args.inputs;
      },
    },
    'resources',
    'dev',
    false
  );
  const { InternalRpcLoadBalancer } = await import(
    './internal_rpc_load_balancer'
  );
  const common = {
    vpcId: 'vpc-1',
    subnetIds: ['subnet-a', 'subnet-b'],
    port: 8449,
    callerSecurityGroups: { 'agent-harness-service': 'sg-harness' },
    targetSecurityGroupId: 'sg-target',
    tags: {},
  };
  new InternalRpcLoadBalancer('fargate-rpc', {
    ...common,
    dnsName: 'fargate-rpc.dev.internal.macro.com',
  });
  new InternalRpcLoadBalancer('instance-rpc', {
    ...common,
    dnsName: 'instance-rpc.dev.internal.macro.com',
    targetType: 'instance',
    healthCheck: { protocol: 'HTTP', port: '8080', path: '/health' },
  });
  await pulumi.runtime.waitForRPCs();
});

function targetGroup(name: string) {
  const group = resources.find(
    (resource) =>
      resource.type === 'aws:lb/targetGroup:TargetGroup' &&
      resource.name === `${name}-targets`
  );
  if (!group) throw new Error(`no target group ${name}`);
  return group.inputs;
}

describe('InternalRpcLoadBalancer', () => {
  test('registers Fargate tasks by IP with a TCP check by default', () => {
    expect(targetGroup('fargate-rpc')).toMatchObject({
      targetType: 'ip',
      port: 8449,
      protocol: 'TCP',
      healthCheck: { protocol: 'TCP', port: 'traffic-port' },
    });
  });

  test('registers EC2 instances with the given health check', () => {
    expect(targetGroup('instance-rpc')).toMatchObject({
      targetType: 'instance',
      port: 8449,
      protocol: 'TCP',
      healthCheck: { protocol: 'HTTP', port: '8080', path: '/health' },
    });
  });

  test('admits only the named callers on the RPC port', () => {
    const ingress = resources.filter(
      (resource) =>
        resource.type ===
          'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule' &&
        resource.name.startsWith('instance-rpc-from-')
    );
    expect(ingress.map((rule) => rule.inputs)).toEqual([
      expect.objectContaining({
        fromPort: 8449,
        toPort: 8449,
        referencedSecurityGroupId: 'sg-harness',
      }),
    ]);
  });
});
