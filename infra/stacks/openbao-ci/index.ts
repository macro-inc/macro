// Main-account roles that `deploy-openbao.yml` assumes through GitHub OIDC,
// and the document storage role's static half of the signing-key grant.
// See AGENTS.md. One stack, `prod`, because the roles are account-wide.
import * as aws from '@pulumi/aws';
import { stack } from '../../packages/shared';
import {
  DOCUMENT_STORAGE_SIGNING_POLICY_NAME,
  deployPolicy,
  deployTrustPolicy,
  ENVIRONMENTS,
  type OpenBaoEnvironment,
  PREVIEW_TRUST_POLICY,
  previewPolicy,
  ROLE_PATH,
  documentStorageSigningPolicy,
} from './policies';

if (stack !== 'prod') {
  throw new Error(
    'openbao-ci holds account-wide roles: deploy only its prod stack'
  );
}

const BASE_NAME = 'openbao-ci';
const tags = { project: BASE_NAME, environment: stack, tech_lead: 'wolf' };
// The workflow asks for one-hour sessions, longer than its `up` job.
const maxSessionDuration = 3600;

const zone = aws.route53.getZoneOutput({
  name: 'macro-internal.com',
  privateZone: false,
});

function deployRole(environment: OpenBaoEnvironment) {
  const role = new aws.iam.Role(`${BASE_NAME}-deploy-main-${environment}`, {
    name: `openbao-deploy-main-${environment}`,
    path: ROLE_PATH,
    description: `GitHub Actions deploys of macro-inc/openbao/${environment}`,
    assumeRolePolicy: JSON.stringify(deployTrustPolicy(environment)),
    maxSessionDuration,
    tags,
  });
  new aws.iam.RolePolicy(`${BASE_NAME}-deploy-main-${environment}`, {
    name: 'deploy',
    role: role.id,
    policy: zone.zoneId.apply((zoneId) =>
      JSON.stringify(deployPolicy(environment, zoneId))
    ),
  });
  return role;
}

const deployRoles = Object.fromEntries(
  (Object.keys(ENVIRONMENTS) as OpenBaoEnvironment[]).map((environment) => [
    environment,
    deployRole(environment).arn,
  ])
);

const previewRole = new aws.iam.Role(`${BASE_NAME}-preview-main`, {
  name: 'openbao-preview-main',
  path: ROLE_PATH,
  description: 'GitHub Actions previews of the openbao stacks (read-only)',
  assumeRolePolicy: JSON.stringify(PREVIEW_TRUST_POLICY),
  maxSessionDuration,
  tags,
});
new aws.iam.RolePolicy(`${BASE_NAME}-preview-main`, {
  name: 'preview',
  role: previewRole.id,
  policy: JSON.stringify(previewPolicy()),
});

// The document storage roles belong to `cloud-storage-service`, which doesn't
// manage their inline policies (no `inlinePolicies`, no exclusive
// attachment), so this one survives its deploys. Only the policy is managed
// here, by role name.
for (const environment of Object.keys(ENVIRONMENTS) as OpenBaoEnvironment[]) {
  new aws.iam.RolePolicy(`${BASE_NAME}-document-storage-sign-${environment}`, {
    name: DOCUMENT_STORAGE_SIGNING_POLICY_NAME,
    role: ENVIRONMENTS[environment].documentStorageRoleName,
    policy: JSON.stringify(documentStorageSigningPolicy(environment)),
  });
}

export const deployMainDevRoleArn = deployRoles.dev;
export const deployMainProdRoleArn = deployRoles.prod;
export const previewMainRoleArn = previewRole.arn;
