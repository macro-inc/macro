// The account vault's auto-unseal key: a multi-Region KMS key and its replica
// in `openbao:replicaRegion`, under one policy.
import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import { DEPLOY_ROLE_ARN } from './account';
import { DURABLE } from './constants';

export function createSealKey(args: {
  name: string;
  alias: string;
  stack: string;
  accountId: string;
  replicaRegion: string;
  /** The only principals that may use the key: the node roles. */
  nodeRoleArns: pulumi.Input<string>[];
  breakGlassRolePattern: string;
  tags: Record<string, string>;
  provider: aws.Provider;
  parent: pulumi.Resource;
}) {
  const { name, alias, stack, replicaRegion, tags, provider, parent } = args;
  const inAccount = { provider, parent };

  // Administration only, and only by the deploy role or break-glass: no
  // data-plane actions and no grants. Key administrators can still rewrite a
  // key policy, so the seal key's policy, grant, disable and deletion events
  // raise alarms (`vault.ts`). The snapshot key's policy starts with it too.
  const keyAdministration = {
    sid: 'AllowKeyAdministration',
    effect: 'Allow',
    principals: [
      { type: 'AWS', identifiers: [`arn:aws:iam::${args.accountId}:root`] },
    ],
    conditions: [
      {
        test: 'ArnLike',
        variable: 'aws:PrincipalArn',
        values: [DEPLOY_ROLE_ARN, args.breakGlassRolePattern],
      },
    ],
    actions: [
      'kms:CancelKeyDeletion',
      'kms:CreateAlias',
      'kms:Delete*',
      'kms:Describe*',
      'kms:Disable*',
      'kms:Enable*',
      'kms:Get*',
      'kms:List*',
      'kms:Put*',
      'kms:ReplicateKey',
      'kms:Revoke*',
      'kms:ScheduleKeyDeletion',
      'kms:TagResource',
      'kms:UntagResource',
      'kms:Update*',
    ],
    resources: ['*'],
  };
  const policy = aws.iam.getPolicyDocumentOutput(
    {
      statements: [
        keyAdministration,
        // The only data-plane use: the node roles, to wrap the root key.
        {
          sid: 'AllowOpenBaoSeal',
          effect: 'Allow',
          principals: [{ type: 'AWS', identifiers: args.nodeRoleArns }],
          actions: ['kms:Encrypt', 'kms:Decrypt', 'kms:DescribeKey'],
          resources: ['*'],
        },
      ],
    },
    inAccount
  ).json;

  // Multi-Region: a vault restored in the replica region from a snapshot
  // unseals with the replica, which holds the same key material.
  const sealKey = new aws.kms.Key(
    `${name}-seal-key`,
    {
      description: `OpenBao auto-unseal for ${stack}`,
      deletionWindowInDays: 30,
      enableKeyRotation: true,
      multiRegion: true,
      policy,
      tags,
    },
    // Losing this key makes the Raft data unrecoverable.
    { ...inAccount, ...DURABLE }
  );
  new aws.kms.Alias(
    `${name}-seal-key-alias`,
    { name: alias, targetKeyId: sealKey.keyId },
    inAccount
  );

  const sealKeyReplica = new aws.kms.ReplicaKey(
    `${name}-seal-key-replica`,
    {
      region: replicaRegion,
      primaryKeyArn: sealKey.arn,
      description: `OpenBao auto-unseal for ${stack} (replica)`,
      deletionWindowInDays: 30,
      policy,
      tags,
    },
    { ...inAccount, ...DURABLE }
  );
  new aws.kms.Alias(
    `${name}-seal-key-replica-alias`,
    { region: replicaRegion, name: alias, targetKeyId: sealKeyReplica.keyId },
    inAccount
  );

  return { keyAdministration, sealKey, sealKeyReplica };
}
