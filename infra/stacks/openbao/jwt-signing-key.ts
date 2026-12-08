import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

/** The only algorithm the key may sign with: ES256 is ECDSA P-256 over SHA-256. */
const SIGNING_ALGORITHM = 'ECDSA_SHA_256';

// Administration without any data-plane action or grant creation: the OpenBao
// account's root can manage the key and its alias but neither sign nor hand out
// grants, so only the statements below can mint logins.
const KEY_ADMINISTRATION_ACTIONS = [
  'kms:CancelKeyDeletion',
  'kms:CreateAlias',
  'kms:DeleteAlias',
  'kms:Describe*',
  'kms:Disable*',
  'kms:Enable*',
  'kms:Get*',
  'kms:List*',
  'kms:Put*',
  'kms:RevokeGrant',
  'kms:ScheduleKeyDeletion',
  'kms:TagResource',
  'kms:UntagResource',
  'kms:UpdateAlias',
  'kms:UpdateKeyDescription',
];

/**
 * The document storage task role of `stack`, in the main account: the only
 * principal that may sign. `infra/stacks/openbao-ci` gives it the matching
 * identity policy, scoped to `jwtSigningKeyAlias(stack)`.
 */
export function documentStorageRoleArn(stack: string): string {
  return `arn:aws:iam::569036502058:role/cloud-storage-service-role-${stack}`;
}

/** What `openbao-ci`'s DSS policy names the key by (`kms:ResourceAliases`). */
export function jwtSigningKeyAlias(stack: string): string {
  return `alias/passwords-jwt-${stack}`;
}

/**
 * The asymmetric KMS key the document storage service signs its ES256 OpenBao
 * login JWTs with. It lives in the dedicated OpenBao AWS account (through
 * `openbaoAccount`); the document storage service stays in the main account
 * and signs cross-account. Its private half never leaves KMS;
 * OpenBao's JWT mounts trust its public half (README "JWT signing key"). Only
 * the document storage task role may sign, and only with ECDSA_SHA_256.
 *
 * This stack writes nothing in the main account for it: the identity half of
 * the cross-account grant is a static inline policy on the document storage
 * role, applied by hand from `infra/stacks/openbao-ci`, so the CI roles that
 * deploy this stack can never rewrite that role's permissions.
 */
export function createJwtSigningKey(args: {
  name: string;
  stack: string;
  openbaoAccount: aws.Provider;
  documentStorageRoleArn: pulumi.Input<string>;
  tags: Record<string, string>;
}) {
  const { name, stack, openbaoAccount, documentStorageRoleArn, tags } = args;
  const accountRootArn = pulumi.interpolate`arn:aws:iam::${
    aws.getCallerIdentityOutput({}, { provider: openbaoAccount }).accountId
  }:root`;
  const key = new aws.kms.Key(
    `${name}-passwords-jwt-key-${stack}`,
    {
      description: `Passwords OpenBao login JWT signing (ES256) for ${stack}`,
      customerMasterKeySpec: 'ECC_NIST_P256',
      keyUsage: 'SIGN_VERIFY',
      deletionWindowInDays: 30,
      policy: aws.iam.getPolicyDocumentOutput({
        statements: [
          {
            sid: 'AllowAccountKeyAdministration',
            effect: 'Allow',
            principals: [{ type: 'AWS', identifiers: [accountRootArn] }],
            actions: KEY_ADMINISTRATION_ACTIONS,
            resources: ['*'],
          },
          {
            sid: 'AllowDocumentStorageSign',
            effect: 'Allow',
            principals: [
              { type: 'AWS', identifiers: [documentStorageRoleArn] },
            ],
            actions: ['kms:Sign'],
            resources: ['*'],
            conditions: [
              {
                test: 'StringEquals',
                variable: 'kms:SigningAlgorithm',
                values: [SIGNING_ALGORITHM],
              },
            ],
          },
          {
            sid: 'AllowDocumentStoragePublicKey',
            effect: 'Allow',
            principals: [
              { type: 'AWS', identifiers: [documentStorageRoleArn] },
            ],
            actions: ['kms:GetPublicKey', 'kms:DescribeKey'],
            resources: ['*'],
          },
        ],
      }).json,
      tags,
    },
    // Replacing the key changes the public key every namespace trusts.
    { provider: openbaoAccount, protect: true, retainOnDelete: true }
  );
  new aws.kms.Alias(
    `${name}-passwords-jwt-key-alias-${stack}`,
    { name: jwtSigningKeyAlias(stack), targetKeyId: key.keyId },
    { provider: openbaoAccount }
  );

  // Read through the deploy role, which can call GetPublicKey; the operators'
  // view-only access can't. Provisioning trusts exactly this PEM.
  const publicKeyPem = aws.kms.getPublicKeyOutput(
    { keyId: key.arn },
    { provider: openbaoAccount }
  ).publicKeyPem;

  return { key, publicKeyPem };
}
