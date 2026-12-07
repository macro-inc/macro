// The connector's KMS keys. Two hold the boundary between the connector and
// the rest of the account: the vault key (every stored credential) and the
// token key (what Macro signs its calls with). Their policies carry explicit
// denies, which beat any IAM allow, so an account admin can't use them
// without first changing a key policy, which pages (`events.ts`).
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';
import { keyAdministrators, VAULT_CONTEXT } from './iam';

type Statement = aws.types.input.iam.GetPolicyDocumentStatementArgs;

/** The disaster-recovery region: the vault key's replica, the backup copies. */
export const REPLICA_REGION = 'us-west-2';
/** Every key here: the longest wait before a scheduled deletion. */
export const DELETION_WINDOW_DAYS = 30;
/** For the keys: losing one loses what it encrypted. */
export const DURABLE = { protect: true, retainOnDelete: true };
/** The token key signs only ES256. */
export const SIGNING_ALGORITHM = 'ECDSA_SHA_256';

export function keyAliases(stackName: string) {
  return {
    vault: `alias/connector-vault-${stackName}`,
    token: `alias/connector-token-${stackName}`,
    database: `alias/connector-db-${stackName}`,
    audit: `alias/connector-audit-${stackName}`,
    secrets: `alias/connector-secrets-${stackName}`,
  };
}

/** Administration without data-plane use and without grants. */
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
  'kms:ReplicateKey',
  'kms:RevokeGrant',
  'kms:ScheduleKeyDeletion',
  'kms:TagResource',
  'kms:UntagResource',
  'kms:Update*',
];

/** Every data-plane action that could produce or reveal a credential's key. */
const VAULT_DATA_ACTIONS = [
  'kms:Decrypt',
  'kms:Encrypt',
  'kms:GenerateDataKey*',
  'kms:ReEncrypt*',
];

const ANYONE = [{ type: 'AWS', identifiers: ['*'] }];

type Administrators = {
  accountRootArn: pulumi.Input<string>;
  deployPrincipalArn: pulumi.Input<string>;
  breakGlassRolePattern: pulumi.Input<string>;
};

/** The deploy identity and break-glass administer; nobody else can change the policy or grant. */
function lockedAdministration(admins: Administrators): Statement[] {
  const administrators = [
    admins.deployPrincipalArn,
    admins.breakGlassRolePattern,
  ];
  return [
    {
      sid: 'AllowKeyAdministration',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [admins.accountRootArn] }],
      actions: KEY_ADMINISTRATION_ACTIONS,
      resources: ['*'],
      conditions: [
        {
          test: 'ArnLike',
          variable: 'aws:PrincipalArn',
          values: administrators,
        },
      ],
    },
    {
      sid: 'DenyPolicyAndGrantChangesToOthers',
      effect: 'Deny',
      principals: ANYONE,
      actions: ['kms:PutKeyPolicy', 'kms:CreateGrant'],
      resources: ['*'],
      conditions: [
        {
          test: 'ArnNotLike',
          variable: 'aws:PrincipalArn',
          values: administrators,
        },
      ],
    },
  ];
}

/**
 * The vault key's policy: only the task role may encrypt or decrypt, and
 * only with the vault's encryption context; nobody may create grants.
 */
export function vaultKeyStatements(args: {
  admins: Administrators;
  taskRoleArn: pulumi.Input<string>;
}): Statement[] {
  return [
    ...lockedAdministration(args.admins),
    {
      sid: 'AllowConnectorTaskUse',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [args.taskRoleArn] }],
      actions: ['kms:Decrypt', 'kms:GenerateDataKey', 'kms:DescribeKey'],
      resources: ['*'],
    },
    {
      sid: 'DenyDataPlaneToOthers',
      effect: 'Deny',
      principals: ANYONE,
      actions: VAULT_DATA_ACTIONS,
      resources: ['*'],
      conditions: [
        {
          test: 'ArnNotEquals',
          variable: 'aws:PrincipalArn',
          values: [args.taskRoleArn],
        },
      ],
    },
    // One statement per key: conditions in one statement are ANDed, and any
    // missing key must refuse the call.
    ...VAULT_CONTEXT.requiredKeys.map(
      (key): Statement => ({
        sid: `DenyWithout${key.replace(/[^A-Za-z0-9]/g, '')}Context`,
        effect: 'Deny',
        principals: ANYONE,
        actions: VAULT_DATA_ACTIONS,
        resources: ['*'],
        conditions: [
          {
            test: 'Null',
            variable: `kms:EncryptionContext:${key}`,
            values: ['true'],
          },
        ],
      })
    ),
    {
      sid: 'DenyOtherPurposes',
      effect: 'Deny',
      principals: ANYONE,
      actions: VAULT_DATA_ACTIONS,
      resources: ['*'],
      conditions: [
        {
          test: 'StringNotEquals',
          variable: `kms:EncryptionContext:${VAULT_CONTEXT.purposeKey}`,
          values: [VAULT_CONTEXT.purpose],
        },
      ],
    },
  ];
}

/**
 * The token key's policy: only Macro's two signers (the agent harness and
 * document storage task roles) may sign, only ES256; the connector reads the
 * public key.
 */
export function tokenKeyStatements(args: {
  admins: Administrators;
  signerRoleArns: pulumi.Input<string>[];
  taskRoleArn: pulumi.Input<string>;
}): Statement[] {
  return [
    ...lockedAdministration(args.admins),
    {
      sid: 'AllowMacroSigners',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: args.signerRoleArns }],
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
      sid: 'AllowPublicKeyRead',
      effect: 'Allow',
      principals: [
        {
          type: 'AWS',
          identifiers: [...args.signerRoleArns, args.taskRoleArn],
        },
      ],
      actions: ['kms:GetPublicKey', 'kms:DescribeKey'],
      resources: ['*'],
    },
    {
      sid: 'DenySignToOthers',
      effect: 'Deny',
      principals: ANYONE,
      actions: ['kms:Sign'],
      resources: ['*'],
      conditions: [
        {
          test: 'ArnNotEquals',
          variable: 'aws:PrincipalArn',
          values: args.signerRoleArns,
        },
      ],
    },
  ];
}

/**
 * A key the account administers through IAM, as AWS's default policy, plus
 * what a service needs. The database, audit and secrets keys: what they
 * protect is guarded elsewhere (the database holds only sealed credentials;
 * the secrets' resource policies deny every other reader).
 */
function accountKeyStatements(
  admins: Administrators,
  extra: Statement[] = []
): Statement[] {
  return [
    {
      sid: 'EnableIamPolicies',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [admins.accountRootArn] }],
      actions: ['kms:*'],
      resources: ['*'],
    },
    ...extra,
  ];
}

/** The agent harness's and document storage's task roles: the only token signers. */
export function macroSignerRoleArns(
  stackName: string
): pulumi.Output<string>[] {
  const harness = new pulumi.StackReference(
    'token-signer-agent-harness-service',
    {
      name: `macro-inc/agent-harness-service/${stackName}`,
    }
  );
  const documentStorage = new pulumi.StackReference(
    'token-signer-cloud-storage-service',
    { name: `macro-inc/cloud-storage-service/${stackName}` }
  );
  return [
    harness.requireOutput(
      'agentHarnessServiceRoleArn'
    ) as pulumi.Output<string>,
    documentStorage.requireOutput(
      'cloudStorageServiceRoleArn'
    ) as pulumi.Output<string>,
  ];
}

export function createKeys(args: {
  tags: Record<string, string>;
  taskRoleArn: pulumi.Input<string>;
}): {
  vaultKey: aws.kms.Key;
  vaultKeyReplica: aws.kms.ReplicaKey;
  tokenKey: aws.kms.Key;
  databaseKey: aws.kms.Key;
  auditKey: aws.kms.Key;
  secretsKey: aws.kms.Key;
  tokenPublicKeys: pulumi.Output<{ kid: string; pem: string }[]>;
} {
  const { tags, taskRoleArn } = args;
  const admins = keyAdministrators();
  const aliases = keyAliases(stack);
  const region = aws.config.requireRegion();
  const policy = (statements: Statement[]) =>
    aws.iam.getPolicyDocumentOutput({ statements }).json;
  const alias = (resourceName: string, name: string, key: aws.kms.Key) =>
    new aws.kms.Alias(resourceName, { name, targetKeyId: key.keyId });

  // Multi-Region: credentials sealed here still open in the replica region
  // after a restore there.
  const vaultPolicy = policy(vaultKeyStatements({ admins, taskRoleArn }));
  const vaultKey = new aws.kms.Key(
    'connector-vault-key',
    {
      description: `connector-service credential vault (${stack})`,
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      enableKeyRotation: true,
      multiRegion: true,
      policy: vaultPolicy,
      tags,
    },
    // Losing it makes every stored credential unreadable.
    DURABLE
  );
  alias('connector-vault-key-alias', aliases.vault, vaultKey);
  const vaultKeyReplica = new aws.kms.ReplicaKey(
    'connector-vault-key-replica',
    {
      region: REPLICA_REGION,
      primaryKeyArn: vaultKey.arn,
      description: `connector-service credential vault (${stack}, replica)`,
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      policy: vaultPolicy,
      tags,
    },
    DURABLE
  );
  new aws.kms.Alias('connector-vault-key-replica-alias', {
    region: REPLICA_REGION,
    name: aliases.vault,
    targetKeyId: vaultKeyReplica.keyId,
  });

  const tokenKey = new aws.kms.Key(
    'connector-token-key',
    {
      description: `connector-service Macro token signing, ES256 (${stack})`,
      customerMasterKeySpec: 'ECC_NIST_P256',
      keyUsage: 'SIGN_VERIFY',
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      policy: policy(
        tokenKeyStatements({
          admins,
          signerRoleArns: macroSignerRoleArns(stack),
          taskRoleArn,
        })
      ),
      tags,
    },
    // Replacing it changes the public key the service trusts.
    DURABLE
  );
  alias('connector-token-key-alias', aliases.token, tokenKey);

  const databaseKey = new aws.kms.Key(
    'connector-db-key',
    {
      description: `connector-service database, snapshots, Performance Insights (${stack})`,
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      enableKeyRotation: true,
      policy: policy(accountKeyStatements(admins)),
      tags,
    },
    DURABLE
  );
  alias('connector-db-key-alias', aliases.database, databaseKey);

  // Its own key rather than the database's: CloudWatch Logs may use it, and
  // only for this stack's audit log group.
  const auditKey = new aws.kms.Key(
    'connector-audit-key',
    {
      description: `connector-service audit log (${stack})`,
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      enableKeyRotation: true,
      policy: policy(
        accountKeyStatements(admins, [
          {
            sid: 'AllowCloudWatchLogs',
            effect: 'Allow',
            principals: [
              {
                type: 'Service',
                identifiers: [`logs.${region}.amazonaws.com`],
              },
            ],
            actions: [
              'kms:Encrypt*',
              'kms:Decrypt*',
              'kms:ReEncrypt*',
              'kms:GenerateDataKey*',
              'kms:Describe*',
            ],
            resources: ['*'],
            conditions: [
              {
                test: 'ArnEquals',
                variable: 'kms:EncryptionContext:aws:logs:arn',
                values: [
                  pulumi.interpolate`arn:aws:logs:${region}:${admins.accountId}:log-group:${auditLogGroupName(stack)}`,
                ],
              },
            ],
          },
        ])
      ),
      tags,
    },
    DURABLE
  );
  alias('connector-audit-key-alias', aliases.audit, auditKey);

  // Not the vault key: Secrets Manager decrypts with its own context
  // (`SecretARN`), which the vault key's context denies would refuse.
  const secretsKey = new aws.kms.Key(
    'connector-secrets-key',
    {
      description: `connector-service provider secrets (${stack})`,
      deletionWindowInDays: DELETION_WINDOW_DAYS,
      enableKeyRotation: true,
      policy: policy(accountKeyStatements(admins)),
      tags,
    },
    // Losing it loses every OAuth client secret stored with it.
    DURABLE
  );
  alias('connector-secrets-key-alias', aliases.secrets, secretsKey);

  // A list, so a second key can be trusted before the first is retired. Read
  // through the deploy identity (`kms:Get*`); the `kid` is the KMS key ID,
  // which Macro's signers put in each token's header.
  const tokenPublicKeys = pulumi
    .all([
      tokenKey.keyId,
      aws.kms.getPublicKeyOutput({ keyId: tokenKey.arn }).publicKeyPem,
    ])
    .apply(([kid, pem]) => [{ kid, pem }]);

  return {
    vaultKey,
    vaultKeyReplica,
    tokenKey,
    databaseKey,
    auditKey,
    secretsKey,
    tokenPublicKeys,
  };
}

/** The audit log group's fixed name (`audit.ts`); the audit key admits only it. */
export function auditLogGroupName(stackName: string): string {
  return `/connector/${stackName}/audit`;
}
