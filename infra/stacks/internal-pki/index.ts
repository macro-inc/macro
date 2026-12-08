import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import * as doppler from '@pulumiverse/doppler';
import {
  KMS_SIGNING_ALGORITHM,
  KmsRootCaCert,
  KmsSignedLeafCert,
} from './kms-certificates';

type RpcService =
  | 'authentication-service'
  | 'email-service'
  | 'calendar-service'
  | 'document-storage-service'
  | 'agent-harness-service'
  | 'search-processing-service'
  | 'slack-import-worker';

const dopplerProjects: Record<RpcService, string> = {
  'authentication-service': 'authentication-service',
  'email-service': 'email-service',
  'calendar-service': 'calendar-service',
  'document-storage-service': 'cloud-storage-service',
  'agent-harness-service': 'agent-harness-service',
  'search-processing-service': 'search-processing-service',
  'slack-import-worker': 'slack-import-worker',
};

const stack = pulumi.getStack();
if (stack !== 'dev' && stack !== 'prod') {
  throw new Error('internal-pki requires a dev or prod stack');
}
const environment = stack === 'prod' ? 'prd' : 'dev';
const region = new pulumi.Config('aws').require('region');
// Read the signing principal from stack config as in openbao/account.ts.
const signingPrincipalArn = new pulumi.Config().require('signingPrincipalArn');
if (
  !/^arn:aws:iam::\d{12}:(role|user)\/[\w+=,.@/-]+$/.test(signingPrincipalArn)
) {
  throw new Error('signingPrincipalArn must name an IAM role or user');
}
const accountId = aws.getCallerIdentityOutput().accountId;
const accountRootArn = pulumi.interpolate`arn:aws:iam::${accountId}:root`;

const keyPolicy = aws.iam.getPolicyDocumentOutput({
  statements: [
    {
      // Account administrators manage the key and recover its policy. Only
      // the explicitly named deployment principal gets access to signing.
      sid: 'AllowAccountKeyAdministration',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [accountRootArn] }],
      actions: [
        'kms:CancelKeyDeletion',
        'kms:DescribeKey',
        'kms:DisableKey',
        'kms:EnableKey',
        'kms:GetKeyPolicy',
        'kms:GetKeyRotationStatus',
        'kms:ListResourceTags',
        'kms:PutKeyPolicy',
        'kms:ScheduleKeyDeletion',
        'kms:TagResource',
        'kms:UntagResource',
        'kms:UpdateKeyDescription',
      ],
      resources: ['*'],
    },
    {
      sid: 'AllowDeploymentReadPublicKey',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [signingPrincipalArn] }],
      actions: ['kms:GetPublicKey'],
      resources: ['*'],
    },
    {
      sid: 'AllowDeploymentSignCertificates',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [signingPrincipalArn] }],
      actions: ['kms:Sign'],
      resources: ['*'],
      conditions: [
        {
          test: 'StringEquals',
          variable: 'kms:SigningAlgorithm',
          values: [KMS_SIGNING_ALGORITHM],
        },
      ],
    },
  ],
}).json;

const caKey = new aws.kms.Key(
  'internal-rpc-ca-signing-key',
  {
    description: `Internal RPC CA (${environment})`,
    customerMasterKeySpec: 'ECC_NIST_P256',
    keyUsage: 'SIGN_VERIFY',
    deletionWindowInDays: 30,
    policy: keyPolicy,
  },
  { protect: true }
);
const ca = new KmsRootCaCert(
  'internal-rpc-kms-ca',
  {
    keyArn: caKey.arn,
    commonName: `Internal RPC CA (${environment})`,
    region,
  },
  { protect: true }
);

for (const [service, project] of Object.entries(dopplerProjects)) {
  const leaf = new KmsSignedLeafCert(`${service}-rpc-kms-leaf`, {
    keyArn: caKey.arn,
    caCertPem: ca.certPem,
    identity: `spiffe://macro.com/${environment}/${service}`,
    region,
  });

  const credentials = {
    INTERNAL_RPC_CERTIFICATE: leaf.certPem,
    INTERNAL_RPC_PRIVATE_KEY: leaf.privateKeyPem,
    INTERNAL_RPC_CA_BUNDLE: ca.certPem,
  };
  for (const [name, value] of Object.entries(credentials)) {
    new doppler.Secret(`${service}-${name}`, {
      project,
      config: environment,
      name,
      value: pulumi.secret(value),
    });
  }
}
