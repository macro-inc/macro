import { beforeAll, describe, expect, mock, test } from 'bun:test';
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

// Part A of the stack (network, private API, public edge, service) on Pulumi's
// mocks, with stand-in roles and audit group: the parts it owns, not part B's.
const resources: pulumi.runtime.MockResourceArgs[] = [];
const IMAGE_URI =
  '569036502058.dkr.ecr.us-east-1.amazonaws.com/connector-service-dev@sha256:abc';
const PUBLIC_HOSTS = ['connect.dev.macro.com', 'connect-dev.macro.com'];
const SERVED_HOST = 'connector.dev.macro.com';
const TUNNEL_HOST = 'connector-tunnel.dev.macro-internal.com';
/** A second private API and public edge without the dev-only options (prod's shape). */
const BARE = 'connector-service-bare';
const DEPLOY_PRINCIPAL = 'arn:aws:iam::569036502058:user/example-deploy';

beforeAll(async () => {
  pulumi.runtime.setAllConfig({ 'aws:region': 'us-east-1' });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        return {
          id: `${args.name}-id`,
          state: {
            ...args.inputs,
            arn: `arn:mock:${args.name}`,
            arnSuffix: `suffix/${args.name}`,
            publicIp: `203.0.113.${resources.length}`,
            serviceName: `com.amazonaws.vpce.${args.name}`,
            fqdn: args.inputs.name,
            dnsName: `${args.name}.elb.example.com`,
            zoneId: args.inputs.zoneId ?? 'Z-alb',
            domainValidationOptions: (
              [
                args.inputs.domainName,
                ...(args.inputs.subjectAlternativeNames ?? []),
              ] as string[]
            ).map((domainName) => ({
              domainName,
              resourceRecordName: `_v.${domainName}`,
              resourceRecordType: 'CNAME',
              resourceRecordValue: `_v.acm.example.com`,
            })),
            dnsEntries: [
              { dnsName: 'vpce.example.com', hostedZoneId: 'Z-vpce' },
            ],
            service: { name: 'connector-service-dev-svc', arn: 'arn:mock:svc' },
          },
        };
      },
      call(args) {
        return { ...args.inputs, id: 'mock' };
      },
    },
    'connector-service',
    'dev',
    false
  );
  mock.module('../../packages/shared', () => ({
    stack: 'dev',
    grafanaTelemetryEnabled: true,
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:mock:sns',
    CLOUDWATCH_KINESIS_STREAM_ROLE_ARN: 'arn:mock:cloudwatch-kinesis-role',
    DATADOG_KINESIS_FIREHOSE_STREAM_ARN: 'arn:mock:datadog-firehose',
  }));
  mock.module('../../packages/resources', () => ({
    DATADOG_API_KEY: 'synthetic',
    DEFAULT_CONTINUE_BEFORE_STEADY_STATE: true,
    EcsDeploymentFailureAlarm: class {},
    GRAFANA_LOG_FORWARD_CONFIG: '[OUTPUT]\n    Name forward',
    fargateLogRouterSidecarContainer: {
      firelensConfiguration: {
        type: 'fluentbit',
        options: { 'enable-ecs-log-metadata': 'true' },
      },
    },
    versionEnvironment: () => ({ name: 'VERSION', value: 'abc' }),
    withTelemetry: (
      _name: string,
      containers: Record<string, unknown>,
      sidecars: { logRouter?: unknown }
    ) => ({ log_router: sidecars.logRouter, ...containers }),
  }));
  mock.module('../../packages/service', () => ({
    EcrImage: class {
      ecr = { url: pulumi.output('repo-url') };
      image = { imageUri: pulumi.output(IMAGE_URI) };
    },
  }));
  const { createNetwork } = await import('./network');
  const { createPrivateApi } = await import('./private-api');
  const { createPublicEdge } = await import('./public-edge');
  const { createSecurityGroups, createService } = await import('./service');

  const tags = { environment: 'dev' };
  const name = 'connector-service-dev';
  const network = createNetwork({
    name: 'connector-dev',
    region: 'us-east-1',
    cidrPrefix: '10.42',
    accountId: '569036502058',
    tags,
  });
  const securityGroups = createSecurityGroups({
    name,
    vpcId: network.vpcId,
    tags,
  });
  const privateApi = createPrivateApi({
    name,
    network,
    hostname: 'connector.dev.macro-internal.com',
    connectionPrincipalArn: DEPLOY_PRINCIPAL,
    sharedVpcId: 'vpc-shared',
    consumerSecurityGroupIds: [
      { name: 'agent-harness-service', id: 'sg-harness' },
      { name: 'document-storage-service', id: 'sg-dss' },
    ],
    zoneId: 'Z-internal',
    tunnel: { groupId: 'sg-tunnel', hostname: TUNNEL_HOST },
    tags,
  });
  const publicEdge = createPublicEdge({
    name,
    network,
    hostnames: PUBLIC_HOSTS,
    served: { hostname: SERVED_HOST, zoneId: 'Z-public' },
    tags,
  });
  createPrivateApi({
    name: BARE,
    network,
    hostname: 'connector.macro-internal.com',
    connectionPrincipalArn: DEPLOY_PRINCIPAL,
    sharedVpcId: 'vpc-shared',
    consumerSecurityGroupIds: [
      { name: 'agent-harness-service', id: 'sg-harness' },
    ],
    zoneId: 'Z-internal',
    tunnel: {},
    tags,
  });
  createPublicEdge({
    name: BARE,
    network,
    hostnames: ['connect.macro.com'],
    tags,
  });
  const role = (roleName: string) =>
    new aws.iam.Role(roleName, { assumeRolePolicy: '{}' });
  createService({
    name,
    region: 'us-east-1',
    network,
    securityGroups,
    roles: {
      taskRole: role('task'),
      executionRole: role('exec'),
      migrationRole: role('migrate'),
    },
    containerSecrets: [
      { name: 'APP_SECRETS_JSON', valueFrom: 'arn:mock:doppler' },
    ],
    auditLogGroupName: '/connector/dev/audit',
    privateApi,
    publicEdge,
    clusterArn: 'arn:mock:cluster',
    clusterName: 'cluster',
    migrationDependsOn: [],
    tags,
  });
  await pulumi.runtime.waitForRPCs();
});

/** The dev-shaped stack's resources of a type (the bare copy's left out). */
function ofType(type: string) {
  return resources.filter(
    (resource) => resource.type === type && !resource.name.startsWith(BARE)
  );
}

/** The bare (prod-shaped) copy's resources of a type. */
function bareOfType(type: string) {
  return resources.filter(
    (resource) => resource.type === type && resource.name.startsWith(BARE)
  );
}

function one(type: string, name?: string) {
  const matches = ofType(type).filter(
    (resource) => name === undefined || resource.name === name
  );
  expect(matches).toHaveLength(1);
  return matches[0].inputs;
}

async function resolved<Value>(value: pulumi.Input<Value>): Promise<Value> {
  return new Promise((resolve) => pulumi.output(value).apply(resolve));
}

describe('network', () => {
  test('a NAT gateway with its own Elastic IP in each of two zones', () => {
    expect(ofType('aws:ec2/natGateway:NatGateway')).toHaveLength(2);
    expect(ofType('aws:ec2/eip:Eip')).toHaveLength(2);
    const subnets = ofType('aws:ec2/subnet:Subnet').map((s) => [
      s.inputs.availabilityZoneId,
      s.inputs.cidrBlock,
    ]);
    expect(subnets.sort()).toEqual(
      [
        ['use1-az6', '10.42.0.0/24'],
        ['use1-az6', '10.42.16.0/20'],
        ['use1-az1', '10.42.1.0/24'],
        ['use1-az1', '10.42.32.0/20'],
      ].sort()
    );
  });

  test('AWS endpoints for KMS, Logs, ECR, Secrets Manager, STS and S3', () => {
    const endpoints = ofType('aws:ec2/vpcEndpoint:VpcEndpoint').filter(
      (endpoint) => endpoint.inputs.vpcId !== 'vpc-shared'
    );
    expect(
      endpoints.map((endpoint) => endpoint.inputs.serviceName).sort()
    ).toEqual(
      ['ecr.api', 'ecr.dkr', 'kms', 'logs', 's3', 'secretsmanager', 'sts']
        .map((service) => `com.amazonaws.us-east-1.${service}`)
        .sort()
    );
  });
});

describe('private API', () => {
  test('an internal NLB terminates TLS and forwards to port 8080', () => {
    expect(
      one('aws:lb/loadBalancer:LoadBalancer', 'connector-service-dev-nlb')
    ).toMatchObject({
      internal: true,
      loadBalancerType: 'network',
    });
    expect(
      one('aws:lb/targetGroup:TargetGroup', 'connector-service-dev-private')
    ).toMatchObject({
      targetType: 'ip',
      protocol: 'TCP',
      port: 8080,
      healthCheck: { path: '/health' },
    });
    expect(
      one('aws:lb/listener:Listener', 'connector-service-dev-private-tls')
    ).toMatchObject({
      port: 443,
      protocol: 'TLS',
    });
  });

  test('PrivateLink admits only this account and accepts without an accepter', () => {
    const endpointService = one(
      'aws:ec2/vpcEndpointService:VpcEndpointService'
    );
    expect(endpointService.acceptanceRequired).toBe(false);
    // Only the deploy principal: never the account root (dev and prod share
    // the account) and never a wildcard.
    expect(endpointService.allowedPrincipals).toEqual([DEPLOY_PRINCIPAL]);
    expect(
      ofType(
        'aws:ec2/vpcEndpointConnectionAccepter:VpcEndpointConnectionAccepter'
      )
    ).toHaveLength(0);
  });

  test("the consumer endpoint admits only the harness's and DSS's groups, and dev's tunnel box", () => {
    const consumerGroup = 'connector-service-dev-consumer-sg-id';
    const rules = ofType(
      'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule'
    ).filter((rule) => rule.inputs.securityGroupId === consumerGroup);
    expect(
      rules.map((rule) => rule.inputs.referencedSecurityGroupId).sort()
    ).toEqual(['sg-dss', 'sg-harness', 'sg-tunnel']);
    for (const rule of rules) {
      expect(rule.inputs).toMatchObject({ fromPort: 443, toPort: 443 });
      expect(rule.inputs.cidrIpv4).toBeUndefined();
    }
  });

  test('adds rules only to its own groups, and none without a tunnel', () => {
    const ownGroups = new Set(
      [
        ...ofType('aws:ec2/securityGroup:SecurityGroup'),
        ...bareOfType('aws:ec2/securityGroup:SecurityGroup'),
      ].map((group) => `${group.name}-id`)
    );
    for (const type of [
      'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule',
      'aws:vpc/securityGroupEgressRule:SecurityGroupEgressRule',
      'aws:ec2/securityGroupRule:SecurityGroupRule',
    ]) {
      for (const rule of [...ofType(type), ...bareOfType(type)]) {
        expect(ownGroups.has(rule.inputs.securityGroupId)).toBe(true);
      }
    }
    expect(
      bareOfType(
        'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule'
      ).filter((rule) => rule.inputs.referencedSecurityGroupId === 'sg-tunnel')
    ).toEqual([]);
  });

  test("dev's tunnel name is on the private certificate, validated here, and resolves to 127.0.0.1", async () => {
    expect(
      one('aws:acm/certificate:Certificate', 'connector-service-dev-private')
    ).toMatchObject({
      domainName: 'connector.dev.macro-internal.com',
      subjectAlternativeNames: [TUNNEL_HOST],
    });
    expect(
      one(
        'aws:route53/record:Record',
        'connector-service-dev-tunnel-validation'
      )
    ).toMatchObject({
      zoneId: 'Z-internal',
      type: 'CNAME',
      name: `_v.${TUNNEL_HOST}`,
    });
    const validation = one(
      'aws:acm/certificateValidation:CertificateValidation',
      'connector-service-dev-private'
    );
    expect(await resolved(validation.validationRecordFqdns)).toEqual([
      '_v.connector.dev.macro-internal.com',
      `_v.${TUNNEL_HOST}`,
    ]);
    expect(
      one('aws:route53/record:Record', 'connector-service-dev-tunnel')
    ).toEqual(
      expect.objectContaining({
        zoneId: 'Z-internal',
        name: TUNNEL_HOST,
        type: 'A',
        records: ['127.0.0.1'],
        ttl: 300,
      })
    );
    // Prod's shape: no tunnel name, record or SAN.
    const bareCertificate = bareOfType('aws:acm/certificate:Certificate').find(
      (c) => c.name === `${BARE}-private`
    );
    expect(bareCertificate?.inputs.subjectAlternativeNames).toEqual([]);
    expect(
      bareOfType('aws:route53/record:Record')
        .map((record) => record.name)
        .sort()
    ).toEqual([`${BARE}-private`, `${BARE}-private-validation`]);
  });

  test('the private name is an alias to the consumer endpoint', () => {
    expect(
      one('aws:route53/record:Record', 'connector-service-dev-private')
    ).toMatchObject({
      zoneId: 'Z-internal',
      name: 'connector.dev.macro-internal.com',
      type: 'A',
    });
  });
});

describe('public edge', () => {
  test('one certificate covers every identity host and the served host', () => {
    expect(
      one('aws:acm/certificate:Certificate', 'connector-service-dev-public')
    ).toMatchObject({
      domainName: PUBLIC_HOSTS[0],
      subjectAlternativeNames: [...PUBLIC_HOSTS.slice(1), SERVED_HOST],
    });
  });

  test('in macro.com, only the served host gets records: its validation and an alias to the ALB', async () => {
    const publicRecords = ofType('aws:route53/record:Record').filter(
      (record) => record.inputs.zoneId !== 'Z-internal'
    );
    expect(publicRecords.map((record) => record.name).sort()).toEqual([
      'connector-service-dev-served',
      'connector-service-dev-served-validation',
    ]);
    for (const record of publicRecords) {
      expect(record.inputs.zoneId).toBe('Z-public');
      expect(record.inputs.allowOverwrite).toBeUndefined();
      for (const identity of PUBLIC_HOSTS) {
        expect(record.inputs.name).not.toContain(identity);
      }
    }
    expect(
      one(
        'aws:route53/record:Record',
        'connector-service-dev-served-validation'
      )
    ).toMatchObject({ name: `_v.${SERVED_HOST}`, type: 'CNAME', ttl: 300 });
    expect(
      one('aws:route53/record:Record', 'connector-service-dev-served')
    ).toMatchObject({
      name: SERVED_HOST,
      type: 'A',
      aliases: [
        {
          name: 'connector-service-dev-alb.elb.example.com',
          zoneId: 'Z-alb',
          evaluateTargetHealth: false,
        },
      ],
    });
    // Waits on the identity hosts' existing records and the served host's own.
    const validation = one(
      'aws:acm/certificateValidation:CertificateValidation',
      'connector-service-dev-public'
    );
    expect(await resolved(validation.validationRecordFqdns)).toEqual(
      [...PUBLIC_HOSTS, SERVED_HOST].map((host) => `_v.${host}`)
    );
  });

  test("prod's shape makes no macro.com record and no SAN beyond its hosts", async () => {
    expect(
      bareOfType('aws:route53/record:Record').filter(
        (record) => record.inputs.zoneId !== 'Z-internal'
      )
    ).toEqual([]);
    const certificate = bareOfType('aws:acm/certificate:Certificate').find(
      (c) => c.name === `${BARE}-public`
    );
    expect(certificate?.inputs).toMatchObject({
      domainName: 'connect.macro.com',
      subjectAlternativeNames: [],
    });
    const validation = bareOfType(
      'aws:acm/certificateValidation:CertificateValidation'
    ).find((v) => v.name === `${BARE}-public`);
    expect(await resolved(validation?.inputs.validationRecordFqdns)).toEqual([
      '_v.connect.macro.com',
    ]);
  });

  test('forwards only the connect, OAuth and health paths; the rest is a 404', () => {
    const https = one(
      'aws:lb/listener:Listener',
      'connector-service-dev-public-https'
    );
    expect(https.defaultActions).toEqual([
      {
        type: 'fixed-response',
        fixedResponse: {
          contentType: 'text/plain',
          statusCode: '404',
          messageBody: 'Not Found',
        },
      },
    ]);
    // The listener's own 404s carry HSTS too (the service sends it on its own).
    expect(https.routingHttpResponseStrictTransportSecurityHeaderValue).toBe(
      'max-age=31536000'
    );
    const rules = ofType('aws:lb/listenerRule:ListenerRule');
    expect(rules).toHaveLength(1);
    expect(rules[0].inputs.conditions).toEqual([
      {
        pathPattern: {
          values: ['/connect/*', '/v1/oauth/*', '/installed', '/health'],
        },
      },
    ]);
    expect(
      one('aws:lb/targetGroup:TargetGroup', 'connector-service-dev-public')
    ).toMatchObject({
      port: 8081,
      protocol: 'HTTP',
    });
    expect(
      one('aws:lb/listener:Listener', 'connector-service-dev-public-http')
        .defaultActions[0]
    ).toMatchObject({ type: 'redirect', redirect: { protocol: 'HTTPS' } });
  });

  test('the WAF rate-limits each IP to 300 requests per 5 minutes on connect and OAuth', () => {
    const acl = one('aws:wafv2/webAcl:WebAcl');
    const rate = acl.rules.find(
      (rule: { statement: { rateBasedStatement?: unknown } }) =>
        rule.statement.rateBasedStatement
    );
    expect(rate.statement.rateBasedStatement).toMatchObject({
      limit: 300,
      evaluationWindowSec: 300,
      aggregateKeyType: 'IP',
    });
    const regex = new RegExp(
      rate.statement.rateBasedStatement.scopeDownStatement.regexMatchStatement
        .regexString
    );
    for (const path of [
      '/connect/abc',
      '/v1/oauth/callback',
      '/v1/oauth/client-metadata.json',
    ]) {
      expect(regex.test(path)).toBe(true);
    }
    for (const path of ['/health', '/v1/oauthx', '/x/connect/']) {
      expect(regex.test(path)).toBe(false);
    }
    // Matched after decoding and normalising, so encoded or dot-segment
    // spellings of a limited path are counted as it.
    expect(
      rate.statement.rateBasedStatement.scopeDownStatement.regexMatchStatement
        .textTransformations
    ).toEqual([
      { priority: 0, type: 'URL_DECODE' },
      { priority: 1, type: 'NORMALIZE_PATH' },
    ]);
    expect(one('aws:wafv2/webAclAssociation:WebAclAssociation')).toBeDefined();
    // The path (`/connect/{session}` is a bearer capability), query and
    // credential headers never reach the WAF logs.
    expect(
      one('aws:wafv2/webAclLoggingConfiguration:WebAclLoggingConfiguration')
        .redactedFields
    ).toEqual([
      { singleHeader: { name: 'authorization' } },
      { singleHeader: { name: 'cookie' } },
      { queryString: {} },
      { uriPath: {} },
    ]);
    expect(
      one('aws:cloudwatch/logGroup:LogGroup', 'connector-service-dev-waf').name
    ).toBe('aws-waf-logs-connector-service-dev');
  });
});

describe('service', () => {
  const service = () => one('awsx:ecs:FargateService');

  test('two tasks at least, behind both target groups, rolled back on failure', async () => {
    const inputs = service();
    expect(inputs.desiredCount).toBe(2);
    expect(inputs.deploymentCircuitBreaker).toEqual({
      enable: true,
      rollback: true,
    });
    expect(
      inputs.loadBalancers.map(
        (lb: { containerPort: number }) => lb.containerPort
      )
    ).toEqual([8080, 8081]);
    expect(one('aws:appautoscaling/target:Target')).toMatchObject({
      minCapacity: 2,
    });
  });

  test('the task group admits only the NLB and the ALB', () => {
    const rules = ofType(
      'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule'
    ).filter(
      (rule) =>
        rule.inputs.securityGroupId === 'connector-service-dev-task-sg-id'
    );
    expect(
      rules
        .map((rule) => [
          rule.inputs.referencedSecurityGroupId,
          rule.inputs.fromPort,
        ])
        .sort()
    ).toEqual(
      [
        ['connector-service-dev-alb-sg-id', 8081],
        ['connector-service-dev-nlb-sg-id', 8080],
      ].sort()
    );
  });

  test('copies audit events to the audit log group through FireLens', async () => {
    const logRouter = service().taskDefinitionArgs.containers.log_router;
    const script = (await resolved(logRouter.command))[0] as string;
    expect(script).toContain(
      'Rule $target ^connector\\.audit$ connector.audit true'
    );
    expect(script).toContain('Name cloudwatch_logs');
    expect(script).toContain('log_group_name /connector/dev/audit');
    expect(script).toContain('Name forward');
    expect(logRouter.firelensConfiguration.options['config-file-value']).toBe(
      '/tmp/connector-firelens.conf'
    );
  });

  test('migrates with the same image before the service, on every new image', async () => {
    const task = one('aws:ecs/taskDefinition:TaskDefinition');
    const [container] = JSON.parse(task.containerDefinitions);
    expect(container).toMatchObject({ image: IMAGE_URI, command: ['migrate'] });
    expect(task.taskRoleArn).toBe('arn:mock:migrate');
    const migration = one('command:local:Command');
    expect(migration.triggers).toEqual([IMAGE_URI]);
    expect(migration.create).toContain('migrate/run-migration.sh');
    expect(migration.environment).toMatchObject({
      CONTAINER: 'migrate',
      SECURITY_GROUP: 'connector-service-dev-migrate-sg-id',
    });
  });

  test('alarms on CPU, memory, 5xx and unhealthy targets on both sides', () => {
    expect(
      ofType('aws:cloudwatch/metricAlarm:MetricAlarm')
        .map((alarm) => alarm.inputs.name)
        .sort()
    ).toEqual(
      [
        'high-cpu',
        'high-mem',
        'private-unhealthy',
        'public-5xx',
        'public-unhealthy',
      ].map((key) => `connector-service-dev-${key}`)
    );
  });
});
