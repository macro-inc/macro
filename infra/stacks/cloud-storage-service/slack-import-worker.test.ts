import { beforeAll, describe, expect, mock, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';
import servicesConfig from '../../../.github/services-config.json';

const stack = process.env.PULUMI_TEST_STACK ?? 'dev';

const resources: pulumi.runtime.MockResourceArgs[] = [];
const calls: pulumi.runtime.MockCallArgs[] = [];
let datadogLookupsBeforeWorker: pulumi.runtime.MockCallArgs[] = [];
const secretArn =
  'arn:aws:secretsmanager:us-east-1:123456789012:secret:doppler';
const grafanaSecretArn =
  'arn:aws:secretsmanager:us-east-1:123456789012:secret:grafana-test';
const datadogSecretArn =
  'arn:aws:secretsmanager:us-east-1:123456789012:secret:datadog-test';

beforeAll(async () => {
  pulumi.runtime.setAllConfig({
    'aws:region': 'us-east-1',
    'cloud-storage-service:deploy_slack_import_worker': 'true',
  });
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
            url: 'example.invalid/worker',
            imageUri: 'example.invalid/worker:latest',
            repository: { id: args.name },
            service: { name: args.name, arn: 'arn:aws:ecs:service/worker' },
          },
        };
      },
      call(args) {
        calls.push(args);
        if (
          args.inputs.name === 'datadog-api-key' ||
          args.inputs.secretId === 'datadog-api-key'
        ) {
          return {
            ...args.inputs,
            arn: datadogSecretArn,
            secretString: 'datadog-secret-must-not-appear-in-resources',
          };
        }
        if (args.inputs.name === 'observability/dev-ingest') {
          return { ...args.inputs, arn: grafanaSecretArn };
        }
        return { ...args.inputs, arn: secretArn, secretString: 'test-only' };
      },
    },
    'slack-import-tests',
    stack,
    false
  );
  // Isolate the shared barrel's ESM cycle, keeping the real Doppler/image helpers.
  mock.module('../../packages/shared', () => ({
    stack,
    grafanaTelemetryEnabled: stack === 'dev',
    grafanaIngestSecretArn: stack === 'dev' ? grafanaSecretArn : undefined,
    config: new pulumi.Config('cloud-storage-service'),
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:aws:sns:us-east-1:123456789012:alerts',
  }));
  // Shared-only stacks must not need the Datadog secret just to import helpers.
  await import('../../packages/shared/src/doppler_environment');
  await pulumi.runtime.waitForRPCs();
  datadogLookupsBeforeWorker = calls.filter(
    (call) =>
      call.inputs.name === 'datadog-api-key' ||
      call.inputs.secretId === 'datadog-api-key'
  );
  const { deploySlackImportWorker } = await import('./slack-import-worker');
  expect(
    deploySlackImportWorker('slack-import-worker-dev', {
      ecsClusterArn: 'cluster',
      vpc: { vpcId: 'vpc', privateSubnetIds: ['private-subnet'] },
      workerPolicyArn: 'scoped-worker-policy',
      stagingBucketName: 'bulk-upload-staging-dev',
      queueName: 'slack-import-queue-dev',
      dlqName: 'slack-import-dlq-dev',
      gatewayUrl: 'https://dev-gateway.macro.com/connection-gateway',
      searchProcessingUrl: 'https://dev-gateway.macro.com/search-processing',
      tags: {},
    })
  ).toBeDefined();
  await pulumi.runtime.waitForRPCs();
});

function resource(type: string): pulumi.runtime.MockResourceArgs {
  const result = resources.find((item) => item.type === type);
  if (!result) throw new Error(`Missing resource ${type}`);
  return result;
}

describe('Slack import Fargate worker', () => {
  test('importing shared ECS helpers does not require the Datadog secret', () => {
    expect(datadogLookupsBeforeWorker).toEqual([]);
  });

  test('default and explicit opt-out create no worker resources or secret lookups', async () => {
    const { deploySlackImportWorker } = await import('./slack-import-worker');
    for (const value of [undefined, 'false']) {
      pulumi.runtime.setAllConfig({
        'aws:region': 'us-east-1',
        ...(value === undefined
          ? {}
          : { 'cloud-storage-service:deploy_slack_import_worker': value }),
      });
      const resourceCount = resources.length;
      const callCount = calls.length;
      expect(
        deploySlackImportWorker('disabled-worker', {
          ecsClusterArn: 'cluster',
          vpc: { vpcId: 'vpc', privateSubnetIds: [] },
          workerPolicyArn: 'policy',
          stagingBucketName: 'staging',
          queueName: 'queue',
          dlqName: 'dlq',
          gatewayUrl: 'https://gateway.invalid',
          searchProcessingUrl: 'https://search.invalid',
          tags: {},
        })
      ).toBeUndefined();
      await pulumi.runtime.waitForRPCs();
      expect(resources.length).toBe(resourceCount);
      expect(calls.length).toBe(callCount);
    }
  });

  test('CI builds the worker and detects import changes in the owning stack', () => {
    const service = servicesConfig.services['document-storage-service'];
    expect(service.stack_path).toBe('infra/stacks/cloud-storage-service/**');
    expect(service.deploy_binaries).toContain('slack_import_worker');
    for (const path of [
      'services/slack_import_service/**',
      'crates/comms/slack_integration/**',
      'crates/comms/channels/**',
      'crates/comms/messages/**',
      'crates/importers/import/**',
      'crates/platform/events/macro_queues/**',
      'crates/platform/config/service_urls/**',
    ]) {
      expect(service.source_paths).toContain(path);
    }
  });

  test('independent no-port service has bounded resources including sidecars', () => {
    const service = resource('awsx:ecs:FargateService').inputs;
    expect(service.desiredCount).toBe(1);
    expect(service.loadBalancers).toBeUndefined();
    expect(service.networkConfiguration).toEqual({
      subnets: ['private-subnet'],
      securityGroups: ['slack-import-worker-dev-sg'],
      assignPublicIp: false,
    });
    const task = service.taskDefinitionArgs;
    expect(task.cpu).toBe('1024');
    expect(task.memory).toBe(stack === 'dev' ? '3072' : '2048');
    expect(task.containers.worker.stopTimeout).toBe(120);
    expect(task.containers.worker.memory).toBe(1536);
    let memory = 0;
    for (const container of Object.values(task.containers) as {
      memory: number;
      memoryReservation?: number;
      portMappings?: unknown[];
    }[]) {
      memory += container.memory;
      expect(container.memoryReservation ?? 0).toBeLessThanOrEqual(
        container.memory
      );
      expect(container.portMappings ?? []).toEqual([]);
    }
    expect(memory).toBe(stack === 'dev' ? 2560 : 2048);
    expect(service.deploymentCircuitBreaker).toEqual({
      enable: true,
      rollback: true,
    });
  });

  test('dedicated task role only receives the scoped import policy, with no ingress', () => {
    expect(
      resource('aws:iam/rolePolicyAttachment:RolePolicyAttachment').inputs
    ).toMatchObject({
      role: 'slack-import-worker-dev-role',
      policyArn: 'scoped-worker-policy',
    });
    const sg = resource('aws:ec2/securityGroup:SecurityGroup').inputs;
    expect(sg.ingress ?? []).toEqual([]);
    expect(
      resources.some((item) =>
        /IngressRule|TargetGroup|ListenerRule/.test(item.type)
      )
    ).toBe(false);
    expect(
      resource('aws:vpc/securityGroupEgressRule:SecurityGroupEgressRule').inputs
    ).toMatchObject({
      cidrIpv4: '0.0.0.0/0',
      ipProtocol: '-1',
    });
  });

  test('uses the worker binary and its own Doppler sync, not the DSS image/config', () => {
    expect(resource('awsx:ecr:Image').inputs.args).toEqual({
      SERVICE_NAME: 'slack_import_worker',
    });
    expect(resource('awsx:ecr:Repository').inputs.name).toBe(
      'slack-import-worker-dev'
    );
    const task = resource('awsx:ecs:FargateService').inputs.taskDefinitionArgs;
    expect(task.taskRole.roleArn).not.toBe(task.executionRole.roleArn);
    expect(task.containers.worker.secrets).toEqual([
      { name: 'APP_SECRETS_JSON', valueFrom: secretArn },
    ]);
    expect(
      resources.some(
        (item) => item.name === 'slack-import-worker-execution-role'
      )
    ).toBe(true);
    expect(
      calls.some(
        (call) =>
          call.inputs.secretId ===
          `/doppler-sync/slack-import-worker/${stack}/doppler`
      )
    ).toBe(true);
  });

  test('keeps runtime telemetry identity alongside Doppler application settings', () => {
    const worker = resource('awsx:ecs:FargateService').inputs.taskDefinitionArgs
      .containers.worker;
    const env = Object.fromEntries(
      worker.environment.map((entry: { name: string; value: string }) => [
        entry.name,
        entry.value,
      ])
    );
    expect(env).toMatchObject({
      ENVIRONMENT: stack,
      DD_SERVICE: 'slack-import-worker',
      DD_ENV: stack,
    });
    expect(env.GRAFANA_OTLP_ENDPOINT).toBe(
      stack === 'dev' ? 'http://127.0.0.1:14317' : undefined
    );
    expect(env.SEARCH_SERVICE_URL).toBeUndefined();
    expect(env.OVERRIDE_SEARCH_SERVICE_URL).toBeUndefined();
  });

  test('telemetry uses runtime secret injection without resolving the Datadog key', () => {
    const task = resource('awsx:ecs:FargateService').inputs.taskDefinitionArgs;
    expect(JSON.stringify(resources)).not.toContain(
      'datadog-secret-must-not-appear-in-resources'
    );
    for (const name of ['datadog_agent', 'log_router']) {
      expect(task.containers[name].environment).not.toContainEqual({
        name: 'DD_API_KEY',
        value: expect.anything(),
      });
      expect(task.containers[name].secrets).toContainEqual({
        name: 'DD_API_KEY',
        valueFrom: datadogSecretArn,
      });
    }
    expect(
      task.containers.worker.logConfiguration.options.apikey
    ).toBeUndefined();
    expect(task.containers.worker.logConfiguration.secretOptions).toEqual([
      { name: 'apikey', valueFrom: datadogSecretArn },
    ]);
    expect(
      calls.filter((call) => call.inputs.secretId === 'datadog-api-key')
    ).toEqual([]);
  });

  test('the execution role can read exactly the application and telemetry secrets', () => {
    const policy = resource('aws:iam/policy:Policy');
    expect(policy.inputs.policy.Statement).toEqual([
      {
        Action: ['secretsmanager:GetSecretValue'],
        Resource:
          stack === 'dev'
            ? [secretArn, datadogSecretArn, grafanaSecretArn]
            : [secretArn, datadogSecretArn],
        Effect: 'Allow',
      },
    ]);
    const executionRole = resources.find(
      (item) =>
        item.type === 'aws:iam/role:Role' &&
        item.name === 'slack-import-worker-execution-role'
    );
    expect(executionRole?.inputs.managedPolicyArns).toContain(
      `arn:aws:mock:us-east-1:123456789012:${policy.name}`
    );
    expect(
      resource('awsx:ecs:FargateService').inputs.taskDefinitionArgs
        .executionRole
    ).toEqual({
      roleArn:
        'arn:aws:mock:us-east-1:123456789012:slack-import-worker-execution-role',
    });
  });
});
