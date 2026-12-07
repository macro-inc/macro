import * as path from 'node:path';
import * as aws from '@pulumi/aws';
import * as awsx from '@pulumi/awsx';
import * as command from '@pulumi/command';
import * as pulumi from '@pulumi/pulumi';
import {
  DATADOG_API_KEY,
  DEFAULT_CONTINUE_BEFORE_STEADY_STATE,
  EcsDeploymentFailureAlarm,
  fargateLogRouterSidecarContainer,
  GRAFANA_LOG_FORWARD_CONFIG,
  versionEnvironment,
  withTelemetry,
} from '../../packages/resources';
import { EcrImage } from '../../packages/service';
import {
  CLOUD_TRAIL_SNS_TOPIC_ARN,
  grafanaTelemetryEnabled,
  stack,
} from '../../packages/shared';
import {
  MAX_TASKS,
  MIGRATION_CPU,
  MIGRATION_LOG_RETENTION_DAYS,
  MIGRATION_MEMORY,
  MIGRATION_TIMEOUT_SECONDS,
  MIN_TASKS,
  PRIVATE_PORT,
  PUBLIC_PORT,
  SERVICE_CPU,
  SERVICE_MEMORY,
  TASK_CPU,
  TASK_MEMORY,
  TLS_PORT,
} from './constants';
import type { Network } from './network';
import type { PrivateApi } from './private-api';
import type { PublicEdge } from './public-edge';

const REPO_ROOT = '../../..';
/** Datadog `service:` and the ECS service's name prefix. */
export const SERVICE_NAME = 'connector-service';
const SERVICE_CONTAINER = 'service';
const MIGRATION_CONTAINER = 'migrate';
/** The `target` of the binary's audit events (`tracing` JSON lines). */
export const AUDIT_TARGET = 'connector.audit';

export type SecurityGroups = {
  task: aws.ec2.SecurityGroup;
  migration: aws.ec2.SecurityGroup;
};

type Roles = {
  taskRole: aws.iam.Role;
  executionRole: aws.iam.Role;
  migrationRole: aws.iam.Role;
};

/**
 * The tasks' and the migration's groups. Both reach anywhere outbound (vendors'
 * APIs through the NAT, the database, the AWS endpoints); inbound, the task
 * group admits only the two load balancers (`createService`), the migration
 * group nothing. The database admits both (database.ts).
 */
export function createSecurityGroups(args: {
  name: string;
  vpcId: pulumi.Input<string>;
  tags: Record<string, string>;
}): SecurityGroups {
  const { name, vpcId, tags } = args;
  const group = (suffix: string, description: string) => {
    const securityGroup = new aws.ec2.SecurityGroup(`${name}-${suffix}-sg`, {
      name: `${name}-${suffix}-sg`,
      vpcId,
      description,
      tags,
    });
    new aws.vpc.SecurityGroupEgressRule(`${name}-${suffix}-out`, {
      securityGroupId: securityGroup.id,
      description: 'Vendors through the NAT, the database, AWS endpoints',
      cidrIpv4: '0.0.0.0/0',
      ipProtocol: '-1',
      tags,
    });
    return securityGroup;
  };
  return {
    task: group(
      'task',
      'Connector tasks: only the private NLB and public ALB in'
    ),
    migration: group('migrate', 'Connector migration task: nothing in'),
  };
}

/**
 * The FireLens config the log router loads: the standard JSON parsing, the
 * Grafana copy where the stack runs Alloy, and the audit route. Every line the
 * service writes still goes to Datadog; a line whose `target` is
 * `connector.audit` is also copied (re-tagged) to the audit log group, which
 * the copy's tag keeps away from the Datadog and Grafana outputs.
 */
export function logRouterScript(args: {
  region: string;
  auditLogGroupName: string;
  grafana: boolean;
}): string {
  const config = [
    ...(args.grafana ? [GRAFANA_LOG_FORWARD_CONFIG] : []),
    `[FILTER]
    Name rewrite_tag
    Match ${SERVICE_CONTAINER}-firelens-*
    Rule $target ^${AUDIT_TARGET.replace('.', '\\.')}$ ${AUDIT_TARGET} true
    Emitter_Name connector_audit`,
    `[OUTPUT]
    Name cloudwatch_logs
    Match ${AUDIT_TARGET}
    region ${args.region}
    log_group_name ${args.auditLogGroupName}
    log_stream_prefix task-
    auto_create_group false`,
  ].join('\n\n');
  return `cat /fluent-bit/configs/parse-json.conf > /tmp/connector-firelens.conf
cat >> /tmp/connector-firelens.conf <<'CONFIG'
${config}
CONFIG
exec /entrypoint.sh`;
}

/**
 * The Fargate service on the shared cluster, in the connector VPC's private
 * subnets, behind both the private NLB (PRIVATE_PORT) and the public ALB
 * (PUBLIC_PORT); the one-off migration task that runs before every update of
 * it; autoscaling and alarms.
 */
export function createService(args: {
  name: string;
  region: string;
  network: Network;
  securityGroups: SecurityGroups;
  roles: Roles;
  /** APP_SECRETS_JSON (Doppler). */
  containerSecrets: { name: string; valueFrom: pulumi.Input<string> }[];
  auditLogGroupName: pulumi.Input<string>;
  privateApi: PrivateApi;
  publicEdge: PublicEdge;
  clusterArn: pulumi.Input<string>;
  clusterName: pulumi.Input<string>;
  /** What the migration needs first: the database and its Doppler config. */
  migrationDependsOn: pulumi.Resource[];
  tags: Record<string, string>;
}) {
  const {
    name,
    region,
    network,
    securityGroups,
    roles,
    containerSecrets,
    privateApi,
    publicEdge,
    clusterArn,
    clusterName,
    tags,
  } = args;

  // --- Network rules --------------------------------------------------------

  const tcp = (port: number) => ({
    ipProtocol: 'tcp',
    fromPort: port,
    toPort: port,
    tags,
  });
  const lbRules = [
    {
      key: 'nlb',
      port: PRIVATE_PORT,
      lb: privateApi.securityGroup,
      what: 'private API (and health checks) from the NLB',
    },
    {
      key: 'alb',
      port: PUBLIC_PORT,
      lb: publicEdge.securityGroup,
      what: 'public pages (and health checks) from the ALB',
    },
  ].flatMap(({ key, port, lb, what }) => [
    new aws.vpc.SecurityGroupIngressRule(`${name}-task-in-${key}`, {
      securityGroupId: securityGroups.task.id,
      description: what,
      referencedSecurityGroupId: lb.id,
      ...tcp(port),
    }),
    new aws.vpc.SecurityGroupEgressRule(`${name}-${key}-out-task`, {
      securityGroupId: lb.id,
      description: `To the connector tasks on ${port}`,
      referencedSecurityGroupId: securityGroups.task.id,
      ...tcp(port),
    }),
  ]);
  const endpointRules = Object.entries(securityGroups).map(
    ([key, group]) =>
      new aws.vpc.SecurityGroupIngressRule(`${name}-endpoints-in-${key}`, {
        securityGroupId: network.endpointSecurityGroupId,
        description: `HTTPS from the connector ${key} group`,
        referencedSecurityGroupId: group.id,
        ...tcp(TLS_PORT),
      })
  );

  // --- Image ---------------------------------------------------------------

  const image = new EcrImage(`${name}-ecr-image`, {
    repositoryId: `${name}-ecr`,
    repositoryName: name,
    imageId: `${name}-image`,
    imagePath: REPO_ROOT,
    dockerfile: 'docker/Dockerfile',
    platform: { family: 'linux', architecture: 'amd64' },
    buildArgs: { SERVICE_NAME: 'connector_service' },
    tags,
  });
  /** By digest: a new image is a new task definition and a new migration. */
  const imageUri = image.image.imageUri;

  // --- Migration -----------------------------------------------------------

  // `connector_service migrate` (ENVIRONMENT and CONNECTOR_DATABASE_URL from
  // APP_SECRETS_JSON) as its own task: the same image, the migration role and
  // group, awslogs so the deploy log can point at its output.
  const migrationLogGroup = new aws.cloudwatch.LogGroup(`${name}-migrate`, {
    name: `/connector/${stack}/migrate`,
    retentionInDays: MIGRATION_LOG_RETENTION_DAYS,
    tags,
  });
  const migrationTask = new aws.ecs.TaskDefinition(`${name}-migrate`, {
    family: `${name}-migrate`,
    requiresCompatibilities: ['FARGATE'],
    networkMode: 'awsvpc',
    cpu: `${MIGRATION_CPU}`,
    memory: `${MIGRATION_MEMORY}`,
    runtimePlatform: {
      operatingSystemFamily: 'LINUX',
      cpuArchitecture: 'X86_64',
    },
    taskRoleArn: roles.migrationRole.arn,
    executionRoleArn: roles.executionRole.arn,
    containerDefinitions: pulumi.jsonStringify([
      {
        name: MIGRATION_CONTAINER,
        image: imageUri,
        essential: true,
        command: ['migrate'],
        secrets: containerSecrets,
        environment: [{ name: 'RUST_BACKTRACE', value: '1' }],
        logConfiguration: {
          logDriver: 'awslogs',
          options: {
            'awslogs-group': migrationLogGroup.name,
            'awslogs-region': region,
            'awslogs-stream-prefix': 'migrate',
          },
        },
      },
    ]),
    tags,
  });
  // Runs on create and whenever its inputs change: a new image (by digest) is
  // a new task definition revision. A failure fails the deploy before the
  // service is touched; the old tasks keep serving.
  const migration = new command.local.Command(
    `${name}-migrate`,
    {
      create: `bash ${path.join(__dirname, 'migrate', 'run-migration.sh')}`,
      environment: {
        CLUSTER: clusterArn,
        TASK_DEFINITION: migrationTask.arn,
        CONTAINER: MIGRATION_CONTAINER,
        SUBNETS: pulumi
          .all(network.privateSubnetIds)
          .apply((ids) => ids.join(',')),
        SECURITY_GROUP: securityGroups.migration.id,
        TIMEOUT_SECONDS: `${MIGRATION_TIMEOUT_SECONDS}`,
        AWS_REGION: region,
      },
      triggers: [imageUri],
    },
    {
      dependsOn: [
        ...args.migrationDependsOn,
        ...network.privateReady,
        ...endpointRules,
      ],
    }
  );

  // --- Service -------------------------------------------------------------

  const service = new awsx.ecs.FargateService(
    name,
    {
      cluster: clusterArn,
      networkConfiguration: {
        subnets: network.privateSubnetIds,
        securityGroups: [securityGroups.task.id],
        assignPublicIp: false,
      },
      desiredCount: MIN_TASKS,
      // As every service: the circuit breaker rolls a release whose tasks never
      // get healthy back, and the deployment-failure alarm reports it.
      continueBeforeSteadyState: DEFAULT_CONTINUE_BEFORE_STEADY_STATE,
      deploymentCircuitBreaker: { enable: true, rollback: true },
      deploymentMinimumHealthyPercent: 100,
      deploymentMaximumPercent: 200,
      healthCheckGracePeriodSeconds: 60,
      propagateTags: 'SERVICE',
      loadBalancers: [
        {
          targetGroupArn: privateApi.targetGroup.arn,
          containerName: SERVICE_CONTAINER,
          containerPort: PRIVATE_PORT,
        },
        {
          targetGroupArn: publicEdge.targetGroup.arn,
          containerName: SERVICE_CONTAINER,
          containerPort: PUBLIC_PORT,
        },
      ],
      taskDefinitionArgs: {
        family: name,
        cpu: `${TASK_CPU}`,
        memory: `${TASK_MEMORY}`,
        taskRole: { roleArn: roles.taskRole.arn },
        executionRole: { roleArn: roles.executionRole.arn },
        runtimePlatform: {
          operatingSystemFamily: 'LINUX',
          cpuArchitecture: 'X86_64',
        },
        containers: withTelemetry(
          SERVICE_NAME,
          {
            [SERVICE_CONTAINER]: {
              name: SERVICE_CONTAINER,
              image: imageUri,
              essential: true,
              stopTimeout: 30,
              cpu: SERVICE_CPU,
              memory: SERVICE_MEMORY,
              environment: [
                versionEnvironment(imageUri),
                { name: 'DD_SERVICE', value: SERVICE_NAME },
                { name: 'DD_ENV', value: stack },
                { name: 'RUST_BACKTRACE', value: '1' },
              ],
              secrets: containerSecrets,
              logConfiguration: {
                logDriver: 'awsfirelens',
                options: {
                  Name: 'datadog',
                  Host: 'http-intake.logs.us5.datadoghq.com',
                  apikey: DATADOG_API_KEY,
                  dd_service: SERVICE_NAME,
                  dd_source: 'fargate',
                  dd_tags: `project:connector, env:${stack}`,
                  provider: 'ecs',
                },
              },
              portMappings: [
                {
                  name: `${name}-private`,
                  appProtocol: 'http',
                  containerPort: PRIVATE_PORT,
                  hostPort: PRIVATE_PORT,
                },
                {
                  name: `${name}-public`,
                  appProtocol: 'http',
                  containerPort: PUBLIC_PORT,
                  hostPort: PUBLIC_PORT,
                },
              ],
            },
          },
          {
            logRouter: {
              firelensConfiguration: {
                type: 'fluentbit',
                options: {
                  ...fargateLogRouterSidecarContainer.firelensConfiguration
                    .options,
                  'config-file-value': '/tmp/connector-firelens.conf',
                },
              },
              entryPoint: ['/bin/sh', '-ec'],
              command: [
                pulumi
                  .output(args.auditLogGroupName)
                  .apply((auditLogGroupName) =>
                    logRouterScript({
                      region,
                      auditLogGroupName,
                      grafana: grafanaTelemetryEnabled,
                    })
                  ),
              ],
            },
          }
        ),
      },
      tags,
    },
    {
      // The migration first; ECS refuses a target group no listener uses.
      dependsOn: [
        migration,
        ...privateApi.ready,
        ...publicEdge.ready,
        ...lbRules,
      ],
    }
  );

  // --- Autoscaling ---------------------------------------------------------

  const scalableTarget = new aws.appautoscaling.Target(`${name}-scaling`, {
    minCapacity: MIN_TASKS,
    maxCapacity: MAX_TASKS,
    resourceId: pulumi.interpolate`service/${clusterName}/${service.service.name}`,
    scalableDimension: 'ecs:service:DesiredCount',
    serviceNamespace: 'ecs',
    tags,
  });
  for (const [key, metric] of [
    ['cpu', 'ECSServiceAverageCPUUtilization'],
    ['memory', 'ECSServiceAverageMemoryUtilization'],
  ] as const) {
    new aws.appautoscaling.Policy(`${name}-scaling-${key}`, {
      policyType: 'TargetTrackingScaling',
      resourceId: scalableTarget.resourceId,
      scalableDimension: scalableTarget.scalableDimension,
      serviceNamespace: scalableTarget.serviceNamespace,
      targetTrackingScalingPolicyConfiguration: {
        targetValue: 70,
        predefinedMetricSpecification: { predefinedMetricType: metric },
        scaleInCooldown: 120,
        scaleOutCooldown: 120,
      },
    });
  }

  // --- Alarms --------------------------------------------------------------

  createAlarms({
    name,
    serviceArn: service.service.arn,
    serviceName: service.service.name,
    clusterName,
    privateApi,
    publicEdge,
    tags,
  });

  return { service, image, migrationTask, migrationLogGroup };
}

/**
 * As calendar-service's (deploy failure, CPU, memory, target 5xx) to the
 * CloudTrail SNS topic, for both target groups. The NLB passes TLS through
 * to plain TCP and sees no HTTP status, so the private side alarms on
 * unhealthy targets instead; the public side has both.
 */
function createAlarms(args: {
  name: string;
  serviceArn: pulumi.Input<string>;
  serviceName: pulumi.Input<string>;
  clusterName: pulumi.Input<string>;
  privateApi: PrivateApi;
  publicEdge: PublicEdge;
  tags: Record<string, string>;
}) {
  const {
    name,
    serviceArn,
    serviceName,
    clusterName,
    privateApi,
    publicEdge,
    tags,
  } = args;
  new EcsDeploymentFailureAlarm(`${name}-deployment-failure`, {
    serviceName: SERVICE_NAME,
    serviceArn,
    tags,
  });
  const alarm = (
    key: string,
    description: string,
    metric: Pick<
      aws.cloudwatch.MetricAlarmArgs,
      'namespace' | 'metricName' | 'statistic' | 'dimensions' | 'threshold'
    >,
    comparisonOperator = 'GreaterThanThreshold'
  ) =>
    new aws.cloudwatch.MetricAlarm(`${name}-${key}`, {
      name: `${name}-${key}`,
      alarmDescription: `${SERVICE_NAME} (${stack}): ${description}`,
      period: 180,
      evaluationPeriods: 1,
      comparisonOperator,
      treatMissingData: 'notBreaching',
      actionsEnabled: true,
      alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
      tags,
      ...metric,
    });
  const ecs = { ClusterName: clusterName, ServiceName: serviceName };
  alarm('high-cpu', 'CPU above 80%', {
    namespace: 'AWS/ECS',
    metricName: 'CPUUtilization',
    statistic: 'Average',
    dimensions: ecs,
    threshold: 80,
  });
  alarm('high-mem', 'memory above 80%', {
    namespace: 'AWS/ECS',
    metricName: 'MemoryUtilization',
    statistic: 'Average',
    dimensions: ecs,
    threshold: 80,
  });
  const publicTarget = {
    LoadBalancer: publicEdge.loadBalancer.arnSuffix,
    TargetGroup: publicEdge.targetGroup.arnSuffix,
  };
  alarm(
    'public-5xx',
    '25 or more 5xx from the public pages in 3 minutes',
    {
      namespace: 'AWS/ApplicationELB',
      metricName: 'HTTPCode_Target_5XX_Count',
      statistic: 'Sum',
      dimensions: publicTarget,
      threshold: 25,
    },
    'GreaterThanOrEqualToThreshold'
  );
  alarm('public-unhealthy', 'an unhealthy target behind the public ALB', {
    namespace: 'AWS/ApplicationELB',
    metricName: 'UnHealthyHostCount',
    statistic: 'Maximum',
    dimensions: publicTarget,
    threshold: 0,
  });
  alarm('private-unhealthy', 'an unhealthy target behind the private NLB', {
    namespace: 'AWS/NetworkELB',
    metricName: 'UnHealthyHostCount',
    statistic: 'Maximum',
    dimensions: {
      LoadBalancer: privateApi.loadBalancer.arnSuffix,
      TargetGroup: privateApi.targetGroup.arnSuffix,
    },
    threshold: 0,
  });
}
