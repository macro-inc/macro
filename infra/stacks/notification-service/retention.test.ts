import { file } from 'bun';
import { beforeAll, expect, mock, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';
import { parse } from 'yaml';

const resources: pulumi.runtime.MockResourceArgs[] = [];
const secretArn =
  'arn:aws:secretsmanager:us-east-1:123456789012:secret:datadog-test';
const grafanaSecretArn =
  'arn:aws:secretsmanager:us-east-1:123456789012:secret:observability/dev-ingest';

beforeAll(async () => {
  pulumi.runtime.setAllConfig({ 'aws:region': 'us-east-1' });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        return {
          id: args.name,
          state: {
            ...args.inputs,
            name: args.inputs.name ?? args.name,
            arn: `arn:aws:mock:us-east-1:123456789012:${args.name}`,
          },
        };
      },
      call(args) {
        return args.inputs;
      },
    },
    'notification-service',
    'dev',
    false
  );
  mock.module('../../packages/shared', () => ({
    stack: 'dev',
    GRAFANA_OTLP_INGEST_URL: 'https://otlp.macro-internal.com',
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:aws:sns:us-east-1:123456789012:alerts',
    CLOUDWATCH_KINESIS_STREAM_ROLE_ARN: 'arn:aws:iam::123456789012:role/logs',
    DATADOG_KINESIS_FIREHOSE_STREAM_ARN:
      'arn:aws:firehose:us-east-1:123456789012:logs',
    GRAFANA_CLOUDWATCH_LOGS_ROLE_ARN:
      'arn:aws:iam::123456789012:role/grafana-logs',
    GRAFANA_CLOUDWATCH_LOGS_STACKS: ['dev'],
    GRAFANA_CLOUDWATCH_LOGS_STREAM_ARN:
      'arn:aws:firehose:us-east-1:123456789012:grafana-logs',
  }));
  mock.module('../../packages/resources', () => ({
    DATADOG_API_KEY_SECRET_ARN: pulumi.output(secretArn),
  }));
  // Keep the real Lambda resources, but don't depend on the test runner's cwd.
  mock.module('../../packages/lambda/src/hash', () => ({
    generateContentHash: () => 'test-source-hash',
  }));
  // Pulumi dynamic-provider closure serialization is Node-only; it is unrelated
  // to the AWS configuration under test.
  mock.module('../../packages/lambda/src/source_code_hash', () => ({
    SourceCodeHash: class extends pulumi.ComponentResource {
      constructor(
        name: string,
        args: { sourceCodeHash: string },
        opts?: pulumi.ComponentResourceOptions
      ) {
        super('test:source:Hash', name, args, opts);
      }
    },
  }));
  const { NotificationRetention } = await import('./retention');
  new NotificationRetention('retention-test', {
    databaseUrl: pulumi.secret('test-database'),
    enabled: false,
    dryRun: true,
    vpc: {
      vpcId: 'vpc-test',
      publicSubnetIds: [],
      privateSubnetIds: ['subnet-test'],
    },
    tags: {},
    grafanaIngestSecretArn: pulumi.output(grafanaSecretArn),
  });
  await pulumi.runtime.waitForRPCs();
});

function resource(
  type: string,
  registered = resources
): pulumi.runtime.MockResourceArgs {
  const value = registered.find((r) => r.type === type);
  if (!value) throw new Error(`Missing ${type}`);
  return value;
}

test('retention has a pinned OTLP collector and consistent service identity', () => {
  const fn = resource('aws:lambda/function:Function').inputs;
  expect(fn.layers).toEqual([
    'arn:aws:lambda:us-east-1:464622532012:layer:Datadog-Extension:101',
    'arn:aws:lambda:us-east-1:184161586896:layer:opentelemetry-collector-amd64-0_24_0:1',
  ]);
  const environment = pulumi.runtime.unwrapRpcSecret(fn.environment);
  expect(environment.variables).toMatchObject({
    DD_SERVICE: 'notification-retention',
    DD_ENV: 'dev',
    DD_SITE: 'us5.datadoghq.com',
    DD_OTLP_CONFIG_RECEIVER_PROTOCOLS_GRPC_ENDPOINT: '127.0.0.1:4317',
    DD_SERVERLESS_LOGS_ENABLED: 'false',
    DD_API_KEY_SECRET_ARN: secretArn,
  });
  expect(environment.variables.DD_API_KEY).toBeUndefined();
  expect(fn.reservedConcurrentExecutions).toBe(1);
});

test('extension access is scoped to the existing Datadog key, not all secrets', () => {
  const policy = JSON.parse(
    resource('aws:iam/rolePolicy:RolePolicy').inputs.policy
  );
  expect(policy.Statement).toEqual([
    {
      Effect: 'Allow',
      Action: 'secretsmanager:GetSecretValue',
      Resource: secretArn,
    },
  ]);
});

test('spans also go to Grafana through a collector that reads its own key', () => {
  const fn = resource('aws:lambda/function:Function').inputs;
  const { variables } = pulumi.runtime.unwrapRpcSecret(fn.environment);
  // The entrypoint's second exporter, to the collector, not Datadog's.
  expect(variables.GRAFANA_OTLP_ENDPOINT).toBe('http://127.0.0.1:14317');
  expect(variables.DD_OTLP_CONFIG_RECEIVER_PROTOCOLS_GRPC_ENDPOINT).toBe(
    '127.0.0.1:4317'
  );
  expect(variables.OPENTELEMETRY_COLLECTOR_CONFIG_URI).toBe(
    'env:GRAFANA_COLLECTOR_CONFIG'
  );
  const config = JSON.parse(variables.GRAFANA_COLLECTOR_CONFIG);
  expect(config.receivers.otlp.protocols.grpc.endpoint).toBe('127.0.0.1:14317');
  expect(config.exporters['otlphttp/grafana']).toEqual({
    endpoint: 'https://otlp.macro-internal.com',
    // A reference the collector resolves at start, never the token.
    headers: { Authorization: `Bearer \${secretsmanager:${grafanaSecretArn}}` },
    timeout: '1500ms',
    sending_queue: { enabled: false },
    retry_on_failure: { enabled: false },
  });
  expect(config.service.pipelines).toEqual({
    traces: { receivers: ['otlp'], exporters: ['otlphttp/grafana'] },
  });
  const policies = resources
    .filter((r) => r.type === 'aws:iam/rolePolicy:RolePolicy')
    .map((r) => JSON.parse(r.inputs.policy).Statement);
  expect(policies).toContainEqual([
    {
      Effect: 'Allow',
      Action: 'secretsmanager:GetSecretValue',
      Resource: grafanaSecretArn,
    },
  ]);
});

test('the function waits for the policies of both keys', async () => {
  const seen: pulumi.ResourceTransformationArgs[] = [];
  const { NotificationRetention } = await import('./retention');
  new NotificationRetention(
    'retention-ordering',
    {
      databaseUrl: pulumi.secret('test-database'),
      enabled: true,
      dryRun: true,
      vpc: {
        vpcId: 'vpc-test',
        publicSubnetIds: [],
        privateSubnetIds: ['subnet-test'],
      },
      tags: {},
      grafanaIngestSecretArn: pulumi.output(grafanaSecretArn),
    },
    {
      transformations: [
        (args) => {
          seen.push(args);
          return undefined;
        },
      ],
    }
  );
  await pulumi.runtime.waitForRPCs();
  const fn = seen.find((r) => r.type === 'aws:lambda/function:Function');
  const dependsOn = fn?.opts.dependsOn;
  if (!Array.isArray(dependsOn)) throw new Error('Missing dependsOn');
  const names = dependsOn.map(
    (dep) => seen.find((r) => r.resource === dep)?.name
  );
  expect(names).toEqual(
    expect.arrayContaining([
      'notification_retention_handler-datadog-key',
      'notification_retention_handler-grafana-key',
    ])
  );
});

test('without the Grafana key, only Datadog gets the spans', async () => {
  const start = resources.length;
  const { NotificationRetention } = await import('./retention');
  new NotificationRetention('retention-datadog-only', {
    databaseUrl: pulumi.secret('test-database'),
    enabled: false,
    dryRun: true,
    vpc: {
      vpcId: 'vpc-test',
      publicSubnetIds: [],
      privateSubnetIds: ['subnet-test'],
    },
    tags: {},
  });
  await pulumi.runtime.waitForRPCs();
  const registered = resources.slice(start);
  const fn = resource('aws:lambda/function:Function', registered).inputs;
  expect(fn.layers).toEqual([
    'arn:aws:lambda:us-east-1:464622532012:layer:Datadog-Extension:101',
  ]);
  const { variables } = pulumi.runtime.unwrapRpcSecret(fn.environment);
  expect(
    Object.keys(variables).filter((key) =>
      /^(GRAFANA|OPENTELEMETRY)_/.test(key)
    )
  ).toEqual([]);
  expect(
    registered.filter((r) => r.type === 'aws:iam/rolePolicy:RolePolicy')
  ).toHaveLength(1);
});

test.each(['dev', 'prod'])('%s uses hourly retention', async (stack) => {
  const parsed: unknown = parse(
    await file(new URL(`./Pulumi.${stack}.yaml`, import.meta.url)).text()
  );
  if (
    !parsed ||
    typeof parsed !== 'object' ||
    !('config' in parsed) ||
    !parsed.config ||
    typeof parsed.config !== 'object'
  ) {
    throw new Error('Missing stack config');
  }
  pulumi.runtime.setAllConfig({
    'aws:region': 'us-east-1',
    ...Object.fromEntries(
      Object.entries(parsed.config)
        .filter(([, value]) => typeof value === 'boolean')
        .map(([key, value]) => [key, String(value)])
    ),
  });
  const config = new pulumi.Config('notification-service');
  const start = resources.length;
  const { NotificationRetention } = await import('./retention');
  new NotificationRetention(`retention-${stack}`, {
    databaseUrl: pulumi.secret('test-database'),
    enabled: config.getBoolean('notification_retention_enabled') ?? false,
    dryRun: config.getBoolean('notification_retention_dry_run') ?? true,
    vpc: {
      vpcId: 'vpc-test',
      publicSubnetIds: [],
      privateSubnetIds: ['subnet-test'],
    },
    tags: { environment: stack },
  });
  await pulumi.runtime.waitForRPCs();
  const registered = resources.slice(start);
  expect(
    resource('aws:cloudwatch/eventRule:EventRule', registered).inputs
  ).toMatchObject({ state: 'ENABLED', scheduleExpression: 'rate(1 hour)' });
  expect(
    JSON.parse(
      resource('aws:cloudwatch/eventTarget:EventTarget', registered).inputs
        .input
    )
  ).toEqual({ dry_run: false });
  expect(
    registered.find(
      (r) =>
        r.type === 'aws:cloudwatch/metricAlarm:MetricAlarm' &&
        r.name === 'notification_retention_handler-missing-invocations'
    )?.inputs
  ).toMatchObject({
    metricQueries: [
      {
        id: 'invocations',
        metric: {
          namespace: 'AWS/Lambda',
          metricName: 'Invocations',
          period: 3600,
          stat: 'Sum',
        },
        returnData: false,
      },
      {
        id: 'hourly_invocations',
        expression: 'FILL(invocations, 0)',
        returnData: true,
      },
    ],
    evaluationPeriods: 3,
    datapointsToAlarm: 3,
    threshold: 1,
    comparisonOperator: 'LessThanThreshold',
    actionsEnabled: true,
    treatMissingData: 'breaching',
  });
});

test('telemetry does not enable cleanup or duplicate the existing log path', () => {
  expect(resource('aws:cloudwatch/eventRule:EventRule').inputs.state).toBe(
    'DISABLED'
  );
  expect(
    JSON.parse(resource('aws:cloudwatch/eventTarget:EventTarget').inputs.input)
  ).toEqual({ dry_run: true });
  expect(
    resource('aws:cloudwatch/logSubscriptionFilter:LogSubscriptionFilter')
      .inputs.destinationArn
  ).toBe('arn:aws:firehose:us-east-1:123456789012:logs');
});

test('Lambda logs go to Datadog and Grafana with the same filter', () => {
  // The mocks can register a resource more than once; key by name.
  const filters = [
    ...new Map(
      resources
        .filter(
          (r) =>
            r.type ===
            'aws:cloudwatch/logSubscriptionFilter:LogSubscriptionFilter'
        )
        .map((r) => [r.name, r.inputs])
    ).values(),
  ];
  expect(filters.map((f) => [f.destinationArn, f.roleArn]).sort()).toEqual([
    [
      'arn:aws:firehose:us-east-1:123456789012:grafana-logs',
      'arn:aws:iam::123456789012:role/grafana-logs',
    ],
    [
      'arn:aws:firehose:us-east-1:123456789012:logs',
      'arn:aws:iam::123456789012:role/logs',
    ],
  ]);
  expect(new Set(filters.map((f) => f.filterPattern)).size).toBe(1);
  expect(new Set(filters.map((f) => f.name)).size).toBe(2);
});
