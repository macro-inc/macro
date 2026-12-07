import { beforeAll, describe, expect, mock, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as pulumi from '@pulumi/pulumi';

const ACCOUNT = '569036502058';
const DEPLOY = `arn:aws:iam::${ACCOUNT}:user/example-deploy`;
const BREAK_GLASS = `arn:aws:iam::${ACCOUNT}:role/aws-reserved/sso.amazonaws.com/*AWSReservedSSO_ConnectorBreakGlass_*`;
const TASK_ROLE = `arn:aws:iam::${ACCOUNT}:role/connector-service/connector-service-task-dev`;
const HARNESS_ROLE = `arn:aws:iam::${ACCOUNT}:role/agent-harness-service-role-dev`;
const DSS_ROLE = `arn:aws:iam::${ACCOUNT}:role/cloud-storage-service-role-dev`;
const ADMINISTRATORS = [DEPLOY, BREAK_GLASS];

const resources: pulumi.runtime.MockResourceArgs[] = [];
let tokenPublicKeys: pulumi.Output<{ kid: string; pem: string }[]>;

beforeAll(async () => {
  pulumi.runtime.setAllConfig({
    'aws:region': 'us-east-1',
    'connector-service:deployPrincipalArn': DEPLOY,
  });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        if (args.type === 'pulumi:pulumi:StackReference') {
          return {
            id: args.name,
            state: {
              outputs: {
                agentHarnessServiceRoleArn: HARNESS_ROLE,
                cloudStorageServiceRoleArn: DSS_ROLE,
              },
            },
          };
        }
        const isKey = args.type === 'aws:kms/key:Key';
        return {
          id: args.name,
          state: {
            ...args.inputs,
            arn: isKey
              ? `arn:aws:kms:us-east-1:${ACCOUNT}:key/${args.name}`
              : undefined,
            keyId: isKey ? `${args.name}-id` : undefined,
          },
        };
      },
      call(args) {
        if (args.token === 'aws:index/getCallerIdentity:getCallerIdentity') {
          return { accountId: ACCOUNT };
        }
        if (args.token === 'aws:kms/getPublicKey:getPublicKey') {
          return { publicKeyPem: `PEM of ${args.inputs.keyId}` };
        }
        if (args.token === 'aws:iam/getPolicyDocument:getPolicyDocument') {
          return { json: JSON.stringify(args.inputs.statements) };
        }
        return args.inputs;
      },
    },
    'connector-service',
    'dev',
    false
  );
  // Avoid the shared barrel's ESM cycle; only these are read.
  mock.module('../../packages/shared', () => ({
    stack: 'dev',
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:aws:sns:us-east-1:0:topic',
  }));
  const { createKeys } = await import('./keys');
  ({ tokenPublicKeys } = createKeys({
    tags: {},
    taskRoleArn: pulumi.output(TASK_ROLE),
  }));
  await pulumi.runtime.waitForRPCs();
});

type Statement = {
  sid: string;
  effect: string;
  principals: { type: string; identifiers: string[] }[];
  actions: string[];
  conditions?: { test: string; variable: string; values: string[] }[];
};

function named(name: string): pulumi.runtime.MockResourceArgs {
  const matches = resources.filter((resource) => resource.name === name);
  expect(matches).toHaveLength(1);
  return matches[0];
}

async function resolved<Value>(value: pulumi.Input<Value>): Promise<Value> {
  return new Promise((resolve) => pulumi.output(value).apply(resolve));
}

async function policy(name: string): Promise<Statement[]> {
  return JSON.parse(await resolved(named(name).inputs.policy as string));
}

function statement(statements: Statement[], sid: string): Statement {
  const found = statements.find((each) => each.sid === sid);
  expect(found).toBeDefined();
  return found as Statement;
}

const ANYONE = [{ type: 'AWS', identifiers: ['*'] }];

describe('every boundary key', () => {
  for (const key of ['connector-vault-key', 'connector-token-key']) {
    test(`${key}: only the deploy identity and break-glass administer, and nobody creates grants or changes the policy otherwise`, async () => {
      const statements = await policy(key);
      const administration = statement(statements, 'AllowKeyAdministration');
      expect(administration.effect).toBe('Allow');
      expect(administration.conditions).toEqual([
        {
          test: 'ArnLike',
          variable: 'aws:PrincipalArn',
          values: ADMINISTRATORS,
        },
      ]);
      for (const action of [
        'kms:*',
        'kms:CreateGrant',
        'kms:Create*',
        'kms:Decrypt',
        'kms:Sign',
        'kms:GenerateDataKey',
      ]) {
        expect(administration.actions).not.toContain(action);
      }
      expect(
        statement(statements, 'DenyPolicyAndGrantChangesToOthers')
      ).toEqual({
        sid: 'DenyPolicyAndGrantChangesToOthers',
        effect: 'Deny',
        principals: ANYONE,
        actions: ['kms:PutKeyPolicy', 'kms:CreateGrant'],
        resources: ['*'],
        conditions: [
          {
            test: 'ArnNotLike',
            variable: 'aws:PrincipalArn',
            values: ADMINISTRATORS,
          },
        ],
      } as Statement);
    });
  }
});

describe('vault key', () => {
  test('is a rotating multi-Region key with a us-west-2 replica, all protected', () => {
    const key = named('connector-vault-key');
    expect(key.inputs.multiRegion).toBe(true);
    expect(key.inputs.enableKeyRotation).toBe(true);
    const replica = named('connector-vault-key-replica');
    expect(replica.inputs.region).toBe('us-west-2');
    expect(replica.inputs.policy).toBe(key.inputs.policy);
    for (const each of [key, replica]) {
      expect(each.custom).toBe(true);
    }
    expect(named('connector-vault-key-alias').inputs.name).toBe(
      'alias/connector-vault-dev'
    );
  });

  test('lets only the task role use it, and denies every other principal explicitly', async () => {
    const statements = await policy('connector-vault-key');
    const use = statement(statements, 'AllowConnectorTaskUse');
    expect(use.principals).toEqual([{ type: 'AWS', identifiers: [TASK_ROLE] }]);
    const deny = statement(statements, 'DenyDataPlaneToOthers');
    expect(deny.effect).toBe('Deny');
    expect(deny.principals).toEqual(ANYONE);
    expect(deny.actions).toEqual([
      'kms:Decrypt',
      'kms:Encrypt',
      'kms:GenerateDataKey*',
      'kms:ReEncrypt*',
    ]);
    expect(deny.conditions).toEqual([
      {
        test: 'ArnNotEquals',
        variable: 'aws:PrincipalArn',
        values: [TASK_ROLE],
      },
    ]);
    // The only allows on the data plane name the task role.
    for (const each of statements.filter((s) => s.effect === 'Allow')) {
      if (each.actions.some((action) => action.startsWith('kms:Decrypt'))) {
        expect(each.principals).toEqual([
          { type: 'AWS', identifiers: [TASK_ROLE] },
        ]);
      }
    }
  });

  test('refuses any call without the context the vault sends', async () => {
    const statements = await policy('connector-vault-key');
    const missing = statements
      .filter((each) => each.conditions?.[0]?.test === 'Null')
      .map((each) => {
        expect(each.effect).toBe('Deny');
        expect(each.principals).toEqual(ANYONE);
        expect(each.actions).toContain('kms:Decrypt');
        expect(each.actions).toContain('kms:GenerateDataKey*');
        expect(each.conditions?.[0]?.values).toEqual(['true']);
        return each.conditions?.[0]?.variable;
      });
    expect(missing.sort()).toEqual([
      'kms:EncryptionContext:macro:connection-id',
      'kms:EncryptionContext:macro:purpose',
      'kms:EncryptionContext:macro:user-sha256',
    ]);
    expect(statement(statements, 'DenyOtherPurposes').conditions).toEqual([
      {
        test: 'StringNotEquals',
        variable: 'kms:EncryptionContext:macro:purpose',
        values: ['connector-credential'],
      },
    ]);
  });

  test("names exactly the context keys the connector's vault sends", async () => {
    // `macro_kms` prefixes each key with `macro:`; the vault's own test pins
    // the full context, so the key policy is held to that file.
    const vaultTest = readFileSync(
      join(
        __dirname,
        '../../../crates/connector/connector/outbound/src/vault/test.rs'
      ),
      'utf8'
    );
    const sent = [...vaultTest.matchAll(/"(macro:[a-z0-9-]+)"\.to_owned\(\)/g)]
      .map((match) => match[1])
      .filter((key) => key !== 'macro:encryption-version');
    const { VAULT_CONTEXT } = await import('./iam');
    expect([...VAULT_CONTEXT.requiredKeys].sort()).toEqual(
      [...new Set(sent)].sort()
    );
    const vault = readFileSync(
      join(
        __dirname,
        '../../../crates/connector/connector/outbound/src/vault.rs'
      ),
      'utf8'
    );
    expect(vault).toContain(`Purpose::new("${VAULT_CONTEXT.purpose}")`);
  });
});

describe('token key', () => {
  test('is a protected ECC P-256 signing key', () => {
    const key = named('connector-token-key');
    expect(key.inputs.customerMasterKeySpec).toBe('ECC_NIST_P256');
    expect(key.inputs.keyUsage).toBe('SIGN_VERIFY');
    expect(named('connector-token-key-alias').inputs.name).toBe(
      'alias/connector-token-dev'
    );
  });

  test('lets only the harness and DSS task roles sign, ES256 only, and denies everyone else', async () => {
    const statements = await policy('connector-token-key');
    const sign = statement(statements, 'AllowMacroSigners');
    expect(sign.principals).toEqual([
      { type: 'AWS', identifiers: [HARNESS_ROLE, DSS_ROLE] },
    ]);
    expect(sign.actions).toEqual(['kms:Sign']);
    expect(sign.conditions).toEqual([
      {
        test: 'StringEquals',
        variable: 'kms:SigningAlgorithm',
        values: ['ECDSA_SHA_256'],
      },
    ]);
    expect(statement(statements, 'DenySignToOthers')).toEqual({
      sid: 'DenySignToOthers',
      effect: 'Deny',
      principals: ANYONE,
      actions: ['kms:Sign'],
      resources: ['*'],
      conditions: [
        {
          test: 'ArnNotEquals',
          variable: 'aws:PrincipalArn',
          values: [HARNESS_ROLE, DSS_ROLE],
        },
      ],
    } as Statement);
    const read = statement(statements, 'AllowPublicKeyRead');
    expect(read.principals[0].identifiers).toContain(TASK_ROLE);
    expect(read.actions).toEqual(['kms:GetPublicKey', 'kms:DescribeKey']);
    // Signing is allowed in exactly one statement.
    expect(
      statements.filter(
        (each) => each.effect === 'Allow' && each.actions.includes('kms:Sign')
      )
    ).toHaveLength(1);
  });

  test('publishes its public key as a list of {kid, pem}', async () => {
    expect(await resolved(tokenPublicKeys)).toEqual([
      {
        kid: 'connector-token-key-id',
        pem: `PEM of arn:aws:kms:us-east-1:${ACCOUNT}:key/connector-token-key`,
      },
    ]);
  });
});

describe('database, audit and secrets keys', () => {
  test('rotate, and the audit key admits CloudWatch Logs for the audit group only', async () => {
    for (const name of [
      'connector-db-key',
      'connector-audit-key',
      'connector-secrets-key',
    ]) {
      expect(named(name).inputs.enableKeyRotation).toBe(true);
    }
    const logs = statement(
      await policy('connector-audit-key'),
      'AllowCloudWatchLogs'
    );
    expect(logs.principals).toEqual([
      { type: 'Service', identifiers: ['logs.us-east-1.amazonaws.com'] },
    ]);
    expect(logs.conditions).toEqual([
      {
        test: 'ArnEquals',
        variable: 'kms:EncryptionContext:aws:logs:arn',
        values: [
          `arn:aws:logs:us-east-1:${ACCOUNT}:log-group:/connector/dev/audit`,
        ],
      },
    ]);
  });

  test('have the fixed aliases', () => {
    expect(named('connector-db-key-alias').inputs.name).toBe(
      'alias/connector-db-dev'
    );
    expect(named('connector-audit-key-alias').inputs.name).toBe(
      'alias/connector-audit-dev'
    );
    expect(named('connector-secrets-key-alias').inputs.name).toBe(
      'alias/connector-secrets-dev'
    );
  });
});

describe('protection', () => {
  test('no key here can be replaced or deleted by a Pulumi change', async () => {
    const { DURABLE } = await import('./keys');
    expect(DURABLE).toEqual({ protect: true, retainOnDelete: true });
    // The mock monitor doesn't see options; the code passes DURABLE to every
    // key and replica (keys.ts), which this reads back from the source.
    const source = readFileSync(join(__dirname, 'keys.ts'), 'utf8');
    const keys = source.match(/new aws\.kms\.(Key|ReplicaKey)\(/g) ?? [];
    const durable = source.match(/^\s+DURABLE\n\s+\);/gm) ?? [];
    expect(keys.length).toBe(6);
    expect(durable.length).toBe(keys.length);
  });
});
