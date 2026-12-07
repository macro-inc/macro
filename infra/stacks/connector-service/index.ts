// The connector service: its own VPC, a PrivateLink private API for Macro's
// services, a WAF-fronted public ALB for the hosted pages, Fargate tasks on the
// shared cluster. See AGENTS.md and README.md.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';
import { get_coparse_api_vpc } from '../../packages/vpc';
import { createAuditLog } from './audit';
import { createBackups } from './backup';
import { createDatabase } from './database';
import { dopplerSync, writeDopplerConfig } from './doppler';
import { createKeyAlerts } from './events';
import { createRoles, grantTaskAccess, keyAdministrators } from './iam';
import { createKeys } from './keys';
import { createNetwork } from './network';
import { createPrivateApi } from './private-api';
import { createPublicEdge } from './public-edge';
import { createProviderSecrets } from './secrets';
import { createSecurityGroups, createService } from './service';
import { readSettings } from './settings';

const settings = readSettings();
const region = aws.config.requireRegion();
const accountId = aws.getCallerIdentityOutput().accountId;
const tags = { environment: stack, project: 'connector-service' };
/** Prefix of every named resource: `connector-service-<stack>`. */
const name = `connector-service-${stack}`;
const sharedVpc = get_coparse_api_vpc();
const internalZone = aws.route53.getZoneOutput({
  name: 'macro-internal.com',
  privateZone: false,
});

// The shared ECS cluster (not tied to a VPC: the tasks use this stack's).
const documentStorage = new pulumi.StackReference('document-storage', {
  name: `macro-inc/document-storage/${stack}`,
});
const clusterArn = documentStorage.requireOutput(
  'cloudStorageClusterArn'
) as pulumi.Output<string>;
const clusterName = documentStorage.requireOutput(
  'cloudStorageClusterName'
) as pulumi.Output<string>;

// The only callers of the private API. DSS exports its group; the agent
// harness doesn't, so its group is found by the name its stack gives it.
const cloudStorageService = new pulumi.StackReference('cloud-storage-service', {
  name: `macro-inc/cloud-storage-service/${stack}`,
});
const consumerSecurityGroupIds = [
  {
    name: 'agent-harness-service',
    id: aws.ec2.getSecurityGroupOutput({
      name: `agent-harness-service-sg-${stack}`,
      vpcId: sharedVpc.vpcId,
    }).id,
  },
  {
    name: 'document-storage-service',
    id: cloudStorageService.requireOutput(
      'cloudStorageServiceSgId'
    ) as pulumi.Output<string>,
  },
];

const network = createNetwork({
  name: `connector-${stack}`,
  region,
  cidrPrefix: settings.cidrPrefix,
  accountId,
  tags,
});
const securityGroups = createSecurityGroups({
  name,
  vpcId: network.vpcId,
  tags,
});

const sync = dopplerSync();
const roles = createRoles({ tags, dopplerSyncSecretArn: sync.syncSecretArn });
const keys = createKeys({ tags, taskRoleArn: roles.taskRole.arn });
const audit = createAuditLog({ tags, kmsKeyArn: keys.auditKey.arn });
const providerSecrets = createProviderSecrets({
  tags,
  kmsKeyArn: keys.secretsKey.arn,
  readerRoleArns: [roles.taskRole.arn],
});
grantTaskAccess({
  tags,
  taskRole: roles.taskRole,
  vaultKeyArn: keys.vaultKey.arn,
  tokenKeyArn: keys.tokenKey.arn,
  secretsKeyArn: keys.secretsKey.arn,
  secretArns: providerSecrets.secretArns,
  auditLogGroupArn: audit.logGroup.arn,
});
const database = createDatabase({
  tags,
  vpcId: network.vpcId,
  subnetIds: network.privateSubnetIds,
  clientSecurityGroupIds: [securityGroups.task.id, securityGroups.migration.id],
  kmsKeyArn: keys.databaseKey.arn,
});
createBackups({
  tags,
  databaseArn: database.instance.arn,
  kmsKeyArn: keys.databaseKey.arn,
});
createKeyAlerts({
  tags,
  keyArns: [keys.vaultKey.arn, keys.tokenKey.arn],
  roleNames: [
    roles.taskRole.name,
    roles.executionRole.name,
    roles.migrationRole.name,
  ],
});
const doppler = writeDopplerConfig({
  databaseUrl: database.url,
  vaultKeyArn: keys.vaultKey.arn,
  tokenKeyId: keys.tokenKey.keyId,
  tokenPublicKeys: keys.tokenPublicKeys,
  secretArns: providerSecrets.secretArns,
  tokenIssuer: settings.tokenIssuer,
  extraTokenPublicKeys: settings.extraTokenPublicKeys,
  writeCallerConfig: settings.writeCallerConfig,
});

const privateApi = createPrivateApi({
  name,
  network,
  hostname: settings.privateHostname,
  connectionPrincipalArn: keyAdministrators().deployPrincipalArn,
  sharedVpcId: sharedVpc.vpcId,
  consumerSecurityGroupIds,
  zoneId: internalZone.zoneId,
  tunnel: {
    // Dev only (settings.ts): an existing SSM box in the shared VPC, looked
    // up like the harness's group; the rule is on this stack's own group.
    groupId:
      settings.tunnelSecurityGroupName === undefined
        ? undefined
        : aws.ec2.getSecurityGroupOutput({
            name: settings.tunnelSecurityGroupName,
            vpcId: sharedVpc.vpcId,
          }).id,
    hostname: settings.tunnelHostname,
  },
  tags,
});
const publicEdge = createPublicEdge({
  name,
  network,
  hostnames: settings.publicHostnames,
  served:
    settings.servedHostname === undefined
      ? undefined
      : {
          hostname: settings.servedHostname,
          zoneId: aws.route53.getZoneOutput({
            name: 'macro.com',
            privateZone: false,
          }).zoneId,
        },
  tags,
});
const service = createService({
  name,
  region,
  network,
  securityGroups,
  roles,
  containerSecrets: sync.containerSecrets,
  auditLogGroupName: audit.logGroup.name,
  privateApi,
  publicEdge,
  clusterArn,
  clusterName,
  migrationDependsOn: [...database.ready, ...doppler.ready],
  tags,
});

/** The NAT gateways' addresses: the service's only egress IPs (vendors may allowlist them). */
export const egressIps = network.natPublicIps;
export const vpcId = network.vpcId;
/** Where the public hostnames' records point when they move here (not made by this stack). */
export const publicLoadBalancerDnsName = publicEdge.loadBalancer.dnsName;
export const publicLoadBalancerZoneId = publicEdge.loadBalancer.zoneId;
export const webAclArn = publicEdge.webAcl.arn;
export const serviceName = service.service.service.name;
export const migrationTaskDefinitionArn = service.migrationTask.arn;
export const migrationLogGroupName = service.migrationLogGroup.name;
export const ecrRepositoryUrl = service.image.ecr.url;
export const privateEndpointServiceName = privateApi.endpointServiceName;
export const privateHostname = settings.privateHostname;
/** The consumer endpoint's DNS name: where a dev SSM port-forward points. */
export const privateEndpointDnsName = privateApi.endpointDnsName;
/** The host the public edge is served on, when it isn't the identity host. */
export const servedHostname = settings.servedHostname;
export const publicHostnames = settings.publicHostnames;
/** CONNECTOR_TOKEN_PUBLIC_KEYS: the token key's public half, `[{kid, pem}]`. */
export const tokenPublicKeys = keys.tokenPublicKeys;
export const tokenKeyArn = keys.tokenKey.arn;
export const vaultKeyArn = keys.vaultKey.arn;
export const databaseEndpoint = database.instance.endpoint;
export const auditLogGroupName = audit.logGroup.name;
export const providerSecretArns = providerSecrets.secretArns;
