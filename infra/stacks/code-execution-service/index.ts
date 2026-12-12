import { config, stack } from '../../packages/shared';
import { get_coparse_api_vpc } from '../../packages/vpc';
import { CodeExecutionHosts } from './host';

const tags = {
  environment: stack,
  tech_lead: 'wolf',
  project: 'code-execution-service',
};

const vpc = get_coparse_api_vpc();

const hosts = new CodeExecutionHosts('code-execution-service', {
  vpcId: vpc.vpcId,
  privateSubnetIds: vpc.privateSubnetIds,
  amiId: config.require('amiId'),
  instanceType: config.require('instanceType'),
  desired: config.requireNumber('desired'),
  tags,
});

export const autoScalingGroupName = hosts.autoScalingGroup.name;
export const hostSecurityGroupId = hosts.hostSecurityGroupId;
export const logGroupName = hosts.logGroupName;
export const repositoryUrl = hosts.repositoryUrl;
