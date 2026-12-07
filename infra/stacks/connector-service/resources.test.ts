// The rest of part B under Pulumi mocks: roles, secrets, database, audit log,
// alerts, backups and the Doppler values. Keys are in `keys.test.ts`.
import { beforeAll, describe, expect, mock, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as pulumi from '@pulumi/pulumi';

const ACCOUNT = '569036502058';
const DEPLOY = `arn:aws:iam::${ACCOUNT}:user/example-deploy`;
const BREAK_GLASS = `arn:aws:iam::${ACCOUNT}:role/aws-reserved/sso.amazonaws.com/*AWSReservedSSO_ConnectorBreakGlass_*`;
const VAULT_KEY = `arn:aws:kms:us-east-1:${ACCOUNT}:key/mrk-vault`;
const TOKEN_KEY_ID = '1234abcd-12ab-34cd-56ef-1234567890ab';
const TOKEN_KEY = `arn:aws:kms:us-east-1:${ACCOUNT}:key/${TOKEN_KEY_ID}`;
const SYNC_SECRET = `arn:aws:secretsmanager:us-east-1:${ACCOUNT}:secret:/doppler-sync/connector-service/dev/doppler-abc`;

const EXTRA_KEY = { kid: 'devtest-example-1', pem: 'TEST PEM' };

const DB_ADDRESS = 'connector-dev.example.us-east-1.rds.amazonaws.com';

const resources: pulumi.runtime.MockResourceArgs[] = [];
let secretArns: pulumi.Output<string>[];
let databaseUrl: pulumi.Output<string>;

beforeAll(async () => {
  pulumi.runtime.setAllConfig({
    'aws:region': 'us-east-1',
    'connector-service:deployPrincipalArn': DEPLOY,
  });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        const arnPrefix: Record<string, string> = {
          'aws:iam/role:Role': `arn:aws:iam::${ACCOUNT}:role/connector-service/`,
          'aws:iam/policy:Policy': `arn:aws:iam::${ACCOUNT}:policy/connector-service/`,
          'aws:secretsmanager/secret:Secret': `arn:aws:secretsmanager:us-east-1:${ACCOUNT}:secret:`,
          'aws:cloudwatch/logGroup:LogGroup': `arn:aws:logs:us-east-1:${ACCOUNT}:log-group:`,
          'aws:rds/instance:Instance': `arn:aws:rds:us-east-1:${ACCOUNT}:db:`,
          'aws:backup/vault:Vault': `arn:aws:backup:us-west-2:${ACCOUNT}:backup-vault:`,
          'aws:kms/key:Key': `arn:aws:kms:us-west-2:${ACCOUNT}:key/`,
        };
        const name =
          args.inputs.name ?? args.inputs.identifier ?? args.name ?? '';
        return {
          id: args.name,
          state: {
            ...args.inputs,
            arn:
              args.type in arnPrefix
                ? `${arnPrefix[args.type]}${name}`
                : undefined,
            result:
              args.type === 'random:index/randomPassword:RandomPassword'
                ? 'generatedpassword'
                : undefined,
            address:
              args.type === 'aws:rds/instance:Instance'
                ? DB_ADDRESS
                : undefined,
            port: args.type === 'aws:rds/instance:Instance' ? 5432 : undefined,
          },
        };
      },
      call(args) {
        if (args.token === 'aws:index/getCallerIdentity:getCallerIdentity') {
          return { accountId: ACCOUNT };
        }
        if (args.token === 'aws:secretsmanager/getSecret:getSecret') {
          return { arn: `secret-arn-of-${args.inputs.name}` };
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
  mock.module('../../packages/shared', () => ({
    stack: 'dev',
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:aws:sns:us-east-1:0:CloudTrailSNS',
  }));
  const { createRoles, grantTaskAccess } = await import('./iam');
  const { createProviderSecrets } = await import('./secrets');
  const { createDatabase } = await import('./database');
  const { createAuditLog } = await import('./audit');
  const { createKeyAlerts } = await import('./events');
  const { createBackups } = await import('./backup');
  const { writeDopplerConfig } = await import('./doppler');

  const tags = { environment: 'dev' };
  const roles = createRoles({ tags, dopplerSyncSecretArn: SYNC_SECRET });
  ({ secretArns } = createProviderSecrets({
    tags,
    kmsKeyArn: 'secrets-key',
    readerRoleArns: [roles.taskRole.arn],
  }));
  const audit = createAuditLog({ tags, kmsKeyArn: 'audit-key' });
  grantTaskAccess({
    tags,
    taskRole: roles.taskRole,
    vaultKeyArn: VAULT_KEY,
    tokenKeyArn: TOKEN_KEY,
    secretsKeyArn: 'secrets-key',
    secretArns,
    auditLogGroupArn: audit.logGroup.arn,
  });
  const database = createDatabase({
    tags,
    vpcId: 'vpc-1',
    subnetIds: ['subnet-a', 'subnet-b'],
    clientSecurityGroupIds: ['sg-task', 'sg-migration'],
    kmsKeyArn: 'db-key',
  });
  databaseUrl = database.url;
  createBackups({
    tags,
    databaseArn: database.instance.arn,
    kmsKeyArn: 'db-key',
  });
  createKeyAlerts({
    tags,
    keyArns: [VAULT_KEY, TOKEN_KEY],
    roleNames: [
      roles.taskRole.name,
      roles.executionRole.name,
      roles.migrationRole.name,
    ],
  });
  writeDopplerConfig({
    databaseUrl: database.url,
    vaultKeyArn: VAULT_KEY,
    tokenKeyId: TOKEN_KEY_ID,
    tokenPublicKeys: pulumi.output([{ kid: TOKEN_KEY_ID, pem: 'PEM' }]),
    extraTokenPublicKeys: [EXTRA_KEY],
    secretArns,
    tokenIssuer: 'authentication-service-dev.macro.com',
    writeCallerConfig: true,
  });
  await pulumi.runtime.waitForRPCs();
});

function ofType(type: string): pulumi.runtime.MockResourceArgs[] {
  return resources.filter((resource) => resource.type === type);
}

function named(name: string): pulumi.runtime.MockResourceArgs {
  const matches = resources.filter((resource) => resource.name === name);
  expect(matches).toHaveLength(1);
  return matches[0];
}

async function resolved<Value>(value: pulumi.Input<Value>): Promise<Value> {
  return new Promise((resolve) => pulumi.output(value).apply(resolve));
}

/** Doppler marks `value` secret, so the mock sees the wire form. */
function unwrapSecret(value: unknown): string {
  return typeof value === 'object' && value !== null && 'value' in value
    ? (value as { value: string }).value
    : (value as string);
}

async function json(value: unknown) {
  return JSON.parse(await resolved(value as string));
}

describe('roles', () => {
  test('the three connector roles carry the fixed names and the boundary', () => {
    const boundary = named('connector-boundary');
    expect(boundary.inputs.name).toBe('connector-service-boundary-dev');
    const byName = Object.fromEntries(
      [
        'connector-task-role',
        'connector-execution-role',
        'connector-migration-role',
      ].map((name) => [name, named(name).inputs])
    );
    expect(byName['connector-task-role'].name).toBe(
      'connector-service-task-dev'
    );
    expect(byName['connector-execution-role'].name).toBe(
      'connector-service-exec-dev'
    );
    expect(byName['connector-migration-role'].name).toBe(
      'connector-service-migrate-dev'
    );
    for (const role of Object.values(byName)) {
      expect(role.permissionsBoundary).toBe(
        `arn:aws:iam::${ACCOUNT}:policy/connector-service/connector-service-boundary-dev`
      );
    }
  });

  test('the boundary allows no IAM, STS or key administration', async () => {
    const document = await json(named('connector-boundary').inputs.policy);
    const actions = document.Statement.flatMap(
      (statement: { Action: string[] }) => statement.Action
    );
    for (const action of actions) {
      expect(action).not.toMatch(/^(iam|sts):/);
      expect(action).not.toMatch(/\*/);
    }
    expect(actions).not.toContain('kms:PutKeyPolicy');
    expect(actions).not.toContain('kms:CreateGrant');
    expect(actions).not.toContain('kms:Sign');
  });

  test('the migration role has no policy at all', () => {
    const policies = [
      ...ofType('aws:iam/rolePolicy:RolePolicy'),
      ...ofType('aws:iam/rolePolicyAttachment:RolePolicyAttachment'),
    ];
    expect(
      policies.filter(
        (policy) => policy.inputs.role === 'connector-service-migrate-dev'
      )
    ).toEqual([]);
  });

  test('the execution role reads only the Doppler config (and the Grafana token in dev)', async () => {
    const document = await json(
      named('connector-execution-secrets').inputs.policy
    );
    expect(document.Statement).toEqual([
      {
        Effect: 'Allow',
        Action: 'secretsmanager:GetSecretValue',
        Resource: [SYNC_SECRET, 'secret-arn-of-observability/dev-ingest'],
      },
    ]);
  });

  test('the task role uses the vault key only under its context, and reads only its own secrets', async () => {
    const document = await json(named('connector-task-access').inputs.policy);
    const bySid = Object.fromEntries(
      document.Statement.map((statement: { Sid: string }) => [
        statement.Sid,
        statement,
      ])
    );
    expect(bySid.SealAndOpenCredentials).toEqual({
      Sid: 'SealAndOpenCredentials',
      Effect: 'Allow',
      Action: ['kms:Decrypt', 'kms:GenerateDataKey'],
      Resource: VAULT_KEY,
      Condition: {
        StringEquals: {
          'kms:EncryptionContext:macro:purpose': 'connector-credential',
        },
      },
    });
    expect(bySid.ReadTokenPublicKey.Action).not.toContain('kms:Sign');
    expect(bySid.ReadProviderSecrets.Resource).toHaveLength(25);
    expect(bySid.WriteAuditLog.Resource).toEqual([
      `arn:aws:logs:us-east-1:${ACCOUNT}:log-group:/connector/dev/audit`,
      `arn:aws:logs:us-east-1:${ACCOUNT}:log-group:/connector/dev/audit:*`,
    ]);
  });
});

describe('provider secrets', () => {
  test("cover exactly the providers in the binary's secrets example", async () => {
    const example = JSON.parse(
      readFileSync(
        join(
          __dirname,
          '../../../services/connector_service/secrets.example.json'
        ),
        'utf8'
      )
    );
    const { PROVIDER_SECRET_IDS } = await import('./secrets');
    expect([...PROVIDER_SECRET_IDS].sort()).toEqual(
      Object.keys(example.providers).sort()
    );
    expect(Object.keys(example)).toEqual(['service', 'providers']);
  });

  test('are created empty, under the fixed names and the secrets key', () => {
    expect(ofType('aws:secretsmanager/secretVersion:SecretVersion')).toEqual(
      []
    );
    const secrets = ofType('aws:secretsmanager/secret:Secret');
    expect(secrets.map((secret) => secret.inputs.name)).toContain(
      'connector/dev/provider/notion'
    );
    expect(secrets.map((secret) => secret.inputs.name)).toContain(
      'connector/dev/service'
    );
    for (const secret of secrets) {
      expect(secret.inputs.kmsKeyId).toBe('secrets-key');
      expect(secret.inputs.secretString).toBeUndefined();
    }
  });

  test('deny reading to everyone but the task role and break-glass', async () => {
    const policies = ofType('aws:secretsmanager/secretPolicy:SecretPolicy');
    expect(policies).toHaveLength(25);
    const [allow, deny] = await json(policies[0].inputs.policy);
    expect(allow.principals).toEqual([
      {
        type: 'AWS',
        identifiers: [
          `arn:aws:iam::${ACCOUNT}:role/connector-service/connector-service-task-dev`,
        ],
      },
    ]);
    expect(deny).toEqual({
      sid: 'DenyReadToOthers',
      effect: 'Deny',
      principals: [{ type: 'AWS', identifiers: ['*'] }],
      actions: ['secretsmanager:GetSecretValue'],
      resources: ['*'],
      conditions: [
        {
          test: 'ArnNotLike',
          variable: 'aws:PrincipalArn',
          values: [
            `arn:aws:iam::${ACCOUNT}:role/connector-service/connector-service-task-dev`,
            BREAK_GLASS,
          ],
        },
      ],
    });
  });
});

describe('database', () => {
  test('is private, encrypted with its key, Multi-AZ and protected, the same in every stack', async () => {
    const db = named('connector-db').inputs;
    expect(db).toMatchObject({
      identifier: 'connector-dev',
      engine: 'postgres',
      engineVersion: '16',
      instanceClass: 'db.t4g.medium',
      publiclyAccessible: false,
      storageEncrypted: true,
      kmsKeyId: 'db-key',
      performanceInsightsEnabled: true,
      performanceInsightsKmsKeyId: 'db-key',
      multiAz: true,
      deletionProtection: true,
      skipFinalSnapshot: false,
      finalSnapshotIdentifier: 'connector-dev-final',
      backupRetentionPeriod: 14,
    });
    expect(db.manageMasterUserPassword).toBeUndefined();
    const params = named('connector-db-params').inputs;
    expect(params.parameters).toEqual([{ name: 'rds.force_ssl', value: '1' }]);
  });

  test('admits Postgres only from the task and migration groups', () => {
    const rules = ofType(
      'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule'
    );
    expect(
      rules.map((rule) => ({
        from: rule.inputs.referencedSecurityGroupId,
        port: rule.inputs.fromPort,
        cidr: rule.inputs.cidrIpv4,
      }))
    ).toEqual([
      { from: 'sg-task', port: 5432, cidr: undefined },
      { from: 'sg-migration', port: 5432, cidr: undefined },
    ]);
    expect(named('connector-db-sg').inputs.egress).toEqual([]);
  });

  test('gives a secret TLS URL', async () => {
    expect(await pulumi.isSecret(databaseUrl)).toBe(true);
    // Credentials, then the instance's address: `user:password` `@` `host`.
    expect(await resolved(databaseUrl)).toBe(
      [
        'postgres://connector:generatedpassword',
        `${DB_ADDRESS}:5432/connector?sslmode=require`,
      ].join('@')
    );
  });
});

describe('audit log', () => {
  test('is /connector/<stack>/audit, a year, under the audit key', () => {
    expect(named('connector-audit-log').inputs).toMatchObject({
      name: '/connector/dev/audit',
      retentionInDays: 365,
      kmsKeyId: 'audit-key',
    });
  });
});

describe('alerts', () => {
  async function pattern(name: string) {
    return json(named(name).inputs.eventPattern);
  }

  test('key changes on both keys and the vault key replica page through the shared topic', async () => {
    const keys = await pattern('connector-key-change');
    expect(keys.source).toEqual(['aws.kms']);
    expect(keys.detail.eventName).toEqual(
      expect.arrayContaining([
        'PutKeyPolicy',
        'CreateGrant',
        'RevokeGrant',
        'DisableKey',
        'ScheduleKeyDeletion',
        'CancelKeyDeletion',
        'UpdateAlias',
      ])
    );
    expect(keys.detail.resources.ARN).toEqual([
      VAULT_KEY,
      TOKEN_KEY,
      `arn:aws:kms:us-west-2:${ACCOUNT}:key/mrk-vault`,
    ]);
    const alarm = named('connector-key-change-alarm').inputs;
    expect(alarm.alarmActions).toEqual([
      'arn:aws:sns:us-east-1:0:CloudTrailSNS',
    ]);
    expect(alarm.metricName).toBe('TriggeredRules');
    // The replica region forwards its key events here.
    expect(named('connector-key-change-replica').inputs.region).toBe(
      'us-west-2'
    );
    expect(await pattern('connector-key-change-replica')).toEqual(keys);
  });

  test('IAM changes to the connector roles and boundary page', async () => {
    const roles = await pattern('connector-role-change');
    expect(roles.detail.requestParameters.roleName).toEqual([
      'connector-service-task-dev',
      'connector-service-exec-dev',
      'connector-service-migrate-dev',
    ]);
    expect(roles.detail.eventName).toEqual(
      expect.arrayContaining([
        'PutRolePolicy',
        'AttachRolePolicy',
        'DetachRolePolicy',
        'DeleteRolePolicy',
        'UpdateAssumeRolePolicy',
        'DeleteRolePermissionsBoundary',
        'PutRolePermissionsBoundary',
      ])
    );
    const boundary = await pattern('connector-boundary-change');
    expect(boundary.detail.requestParameters.policyArn).toEqual([
      `arn:aws:iam::${ACCOUNT}:policy/connector-service/connector-service-boundary-dev`,
    ]);
  });
});

describe('backups', () => {
  test('run daily and copy to a us-west-2 vault under a us-west-2 key', () => {
    const plan = named('connector-backup-plan').inputs;
    const [rule] = plan.rules;
    expect(rule.schedule).toBe('cron(0 5 * * ? *)');
    expect(rule.copyActions[0].destinationVaultArn).toBe(
      `arn:aws:backup:us-west-2:${ACCOUNT}:backup-vault:connector-dev`
    );
    const copyVault = named('connector-backup-copy-vault').inputs;
    expect(copyVault.region).toBe('us-west-2');
    expect(named('connector-backup-copy-key').inputs.region).toBe('us-west-2');
    expect(copyVault.kmsKeyArn).toContain('arn:aws:kms:us-west-2:');
    expect(named('connector-backup-selection').inputs.resources).toEqual([
      `arn:aws:rds:us-east-1:${ACCOUNT}:db:connector-dev`,
    ]);
  });
});

describe('doppler', () => {
  /** The values written to one Doppler project, by key. */
  async function written(project: string): Promise<Record<string, string>> {
    const secrets = ofType('doppler:index/secret:Secret').filter(
      (secret) => secret.inputs.project === project
    );
    for (const secret of secrets) {
      expect(secret.inputs.config).toBe('dev');
    }
    return Object.fromEntries(
      await Promise.all(
        secrets.map(async (secret) => [
          secret.inputs.name,
          unwrapSecret(await resolved(secret.inputs.value)),
        ])
      )
    );
  }

  test("writes only its own and its two callers' projects", () => {
    expect(
      [
        ...new Set(
          ofType('doppler:index/secret:Secret').map((s) => s.inputs.project)
        ),
      ].sort()
    ).toEqual([
      'agent-harness-service',
      'cloud-storage-service',
      'connector-service',
    ]);
  });

  test('writes exactly what the binary reads, and none of the retired token variables', async () => {
    const values = await written('connector-service');
    expect(Object.keys(values).sort()).toEqual([
      'CONNECTOR_DATABASE_URL',
      'CONNECTOR_EVENTS_SIGNING_SECRET',
      'CONNECTOR_KMS_KEY_ID',
      'CONNECTOR_SECRET_IDS',
      'CONNECTOR_TOKEN_AUDIENCE',
      'CONNECTOR_TOKEN_ISSUER',
      'CONNECTOR_TOKEN_PUBLIC_KEYS',
      'ENVIRONMENT',
      'PORT',
      'PUBLIC_PORT',
    ]);
    expect(values).toMatchObject({
      ENVIRONMENT: 'dev',
      PORT: '8080',
      PUBLIC_PORT: '8081',
      CONNECTOR_KMS_KEY_ID: VAULT_KEY,
      CONNECTOR_TOKEN_AUDIENCE: 'connector-service-dev',
      CONNECTOR_TOKEN_ISSUER: 'authentication-service-dev.macro.com',
    });
    // The KMS key first, then dev's test keys.
    expect(JSON.parse(values.CONNECTOR_TOKEN_PUBLIC_KEYS)).toEqual([
      { kid: TOKEN_KEY_ID, pem: 'PEM' },
      EXTRA_KEY,
    ]);
    const ids = JSON.parse(values.CONNECTOR_SECRET_IDS);
    expect(ids).toHaveLength(25);
    expect(ids).toContain(
      `arn:aws:secretsmanager:us-east-1:${ACCOUNT}:secret:connector/dev/service`
    );
  });

  test("gives the callers the token key's ID and the harness the events secret it shares with the connector", async () => {
    const connector = await written('connector-service');
    const harness = await written('agent-harness-service');
    const documentStorage = await written('cloud-storage-service');
    expect(harness).toEqual({
      CONNECTOR_TOKEN_KMS_KEY_ID: TOKEN_KEY_ID,
      CONNECTOR_EVENTS_SIGNING_SECRET:
        connector.CONNECTOR_EVENTS_SIGNING_SECRET,
    });
    expect(documentStorage).toEqual({
      CONNECTOR_TOKEN_KMS_KEY_ID: TOKEN_KEY_ID,
    });
    // The kid the connector trusts is the ID the signers name.
    expect(JSON.parse(connector.CONNECTOR_TOKEN_PUBLIC_KEYS)[0].kid).toBe(
      harness.CONNECTOR_TOKEN_KMS_KEY_ID
    );
  });

  test('writes no caller project when writeCallerConfig is off, and its own values either way', async () => {
    const { dopplerSecrets } = await import('./doppler');
    const secrets = (writeCallerConfig: boolean) =>
      dopplerSecrets({
        stackName: 'dev',
        databaseUrl: 'url',
        vaultKeyArn: VAULT_KEY,
        tokenKeyId: TOKEN_KEY_ID,
        tokenPublicKeys: [{ kid: TOKEN_KEY_ID, pem: 'PEM' }],
        extraTokenPublicKeys: [],
        secretArns: [],
        tokenIssuer: 'iss',
        eventsSigningSecret: 'secret',
        writeCallerConfig,
      });
    const projects = (writeCallerConfig: boolean) =>
      [...new Set(secrets(writeCallerConfig).map((s) => s.project))].sort();
    expect(projects(false)).toEqual(['connector-service']);
    expect(projects(true)).toEqual([
      'agent-harness-service',
      'cloud-storage-service',
      'connector-service',
    ]);
    const own = (writeCallerConfig: boolean) =>
      secrets(writeCallerConfig)
        .filter((s) => s.project === 'connector-service')
        .map((s) => s.resourceName);
    expect(own(false)).toEqual(own(true));
  });

  test('the events secret is generated, 64 alphanumerics', () => {
    const [password] = ofType(
      'random:index/randomPassword:RandomPassword'
    ).filter((r) => r.name === 'connector-events-signing-secret');
    expect(password.inputs).toMatchObject({ length: 64, special: false });
  });

  test('names the config prod writes to', async () => {
    const { dopplerConfig, dopplerSyncSecretName } = await import('./doppler');
    expect(dopplerConfig('prod')).toBe('prd');
    expect(dopplerConfig('dev')).toBe('dev');
    expect(dopplerSyncSecretName('prod')).toBe(
      '/doppler-sync/connector-service/prod/doppler'
    );
  });
});
