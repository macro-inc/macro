// The connector service: its own VPC, a PrivateLink private API for Macro's
// services, a WAF-fronted public ALB for the hosted pages, Fargate tasks on the
// shared cluster. See AGENTS.md and README.md.
import * as aws from '@pulumi/aws';
import { stack } from '../../packages/shared';
import { createAuditLog } from './audit';
import { createBackups } from './backup';
import { createDatabase } from './database';
import { dopplerSync, writeDopplerConfig } from './doppler';
import { createKeyAlerts } from './events';
import { createRoles, grantTaskAccess } from './iam';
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

const network = createNetwork({
  name: `connector-${stack}`,
  region,
  cidrPrefix: settings.cidrPrefix,
  accountId,
  tags,
});
const securityGroups = createSecurityGroups({ vpcId: network.vpcId, tags });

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
  clientSecurityGroupIds: [
    securityGroups.task.id,
    securityGroups.migration.id,
  ],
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
  tokenPublicKeys: keys.tokenPublicKeys,
  secretArns: providerSecrets.secretArns,
  tokenIssuer: settings.tokenIssuer,
});

const privateApi = createPrivateApi({
  network,
  hostname: settings.privateHostname,
  tags,
});
const publicEdge = createPublicEdge({
  network,
  hostnames: settings.publicHostnames,
  tags,
});
createService({
  network,
  securityGroups,
  roles,
  containerSecrets: sync.containerSecrets,
  auditLogGroupName: audit.logGroup.name,
  privateApi,
  publicEdge,
  migrationDependsOn: [...database.ready, ...doppler.ready],
  tags,
});

/** The NAT gateways' addresses: the service's only egress IPs (vendors may allowlist them). */
export const egressIps = network.natPublicIps;
export const vpcId = network.vpcId;
export const publicLoadBalancerDnsName = publicEdge.loadBalancer.dnsName;
export const privateEndpointServiceName = privateApi.endpointServiceName;
export const privateHostname = settings.privateHostname;
export const publicHostnames = settings.publicHostnames;
/** CONNECTOR_TOKEN_PUBLIC_KEYS: the token key's public half, `[{kid, pem}]`. */
export const tokenPublicKeys = keys.tokenPublicKeys;
export const tokenKeyArn = keys.tokenKey.arn;
export const vaultKeyArn = keys.vaultKey.arn;
export const databaseEndpoint = database.instance.endpoint;
export const auditLogGroupName = audit.logGroup.name;
export const providerSecretArns = providerSecrets.secretArns;
