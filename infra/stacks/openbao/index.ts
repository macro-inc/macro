// Hosted OpenBao for Passwords. See AGENTS.md and README.md.
//
// Every environment runs the account vault (`vault.ts`) in the OpenBao AWS
// account and the JWT signing key DSS logs in with. Dev also still runs the
// legacy vault in the main account (`legacy-vault.ts`, `openbao:legacyVault`),
// which holds the vault's name until it is removed (README "Moving the vault
// to the OpenBao account").
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';
import { get_coparse_api_vpc } from '../../packages/vpc';
import { openbaoAccount } from './account';
import { BASE_NAME, TAGS } from './constants';
import { createJwtSigningKey, documentStorageRoleArn } from './jwt-signing-key';
import { createLegacyVault } from './legacy-vault';
import { readTopology } from './topology';
import { AccountVault } from './vault';

const region = aws.config.requireRegion();
const topology = readTopology();
const vpc = get_coparse_api_vpc();
const zone = aws.route53.getZoneOutput({
  name: 'macro-internal.com',
  privateZone: false,
});

// Only the document storage service (which hosts Passwords) may call the vault.
const cloudStorageService = new pulumi.StackReference('cloud-storage-service', {
  name: `macro-inc/cloud-storage-service/${stack}`,
});
const documentStorageSecurityGroupId = cloudStorageService.requireOutput(
  'cloudStorageServiceSgId'
) as pulumi.Output<string>;

const jwtSigningKey = createJwtSigningKey({
  name: BASE_NAME,
  stack,
  openbaoAccount,
  documentStorageRoleArn: documentStorageRoleArn(stack),
  tags: TAGS,
});
/** DSS's `PASSWORDS_JWT_KMS_KEY_ID` (its Doppler config for this environment). */
export const passwordsJwtKmsKeyArn = jwtSigningKey.key.arn;
/** The public half every OpenBao JWT mount trusts (not a secret). */
export const passwordsJwtPublicKeyPem = jwtSigningKey.publicKeyPem;

const legacy = topology.legacyVault
  ? createLegacyVault({
      region,
      vpc,
      documentStorageSecurityGroupId,
      zoneId: zone.zoneId,
      hostname: topology.hostname,
    })
  : undefined;
export const address = legacy?.address;
export const serviceName = legacy?.serviceName;
export const sealKeyArn = legacy?.sealKeyArn;
export const fileSystemId = legacy?.fileSystemId;
export const fileSystemArn = legacy?.fileSystemArn;
export const backupRoleArn = legacy?.backupRoleArn;
export const backupVaultName = legacy?.backupVaultName;

const accountVault = new AccountVault(`${BASE_NAME}-account-vault`, {
  region,
  documentStorageSecurityGroupId,
  sharedVpcId: vpc.vpcId,
  zoneId: zone.zoneId,
  // While the legacy vault serves the name, its record stays the legacy one.
  publishHostname: !topology.legacyVault,
});
export const account = accountVault.outputs;
