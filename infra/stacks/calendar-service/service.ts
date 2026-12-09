import * as aws from '@pulumi/aws';
import * as awsx from '@pulumi/awsx';
import * as pulumi from '@pulumi/pulumi';
import {
  DATADOG_API_KEY,
  DEFAULT_CONTINUE_BEFORE_STEADY_STATE,
  EcsDeploymentFailureAlarm,
  INTERNAL_RPC_STOP_TIMEOUT_SECONDS,
  InternalRpcLoadBalancer,
  versionEnvironment,
  withTelemetry,
  ServiceTargetGroup,
} from '../../packages/resources';
import { EcrImage } from '../../packages/service';
import {
  BASE_DOMAIN,
  CLOUD_TRAIL_SNS_TOPIC_ARN,
  config,
  DopplerEcsEnvironment,
  getGatewayAlb,
  getKafkaClusterPolicy,
  GatewayService,
  stack,
} from '../../packages/shared';

const gatewayLoadBalancer = getGatewayAlb();

const BASE_NAME = pulumi.getProject();
const REPO_ROOT = '../../..';
/** The internal gRPC API's container port (`calendar_service::rpc`). */
const RPC_PORT = 8451;

type CreateCalendarServiceArgs = {
  calendarBackfillQueueArn: pulumi.Output<string> | string;
  linkManagerQueueArn: pulumi.Output<string> | string;
  vpc: {
    vpcId: pulumi.Output<string> | string;
    privateSubnetIds: pulumi.Output<string[]> | string[];
  };
  tags: { [key: string]: string };
  containerEnvVars: { name: string; value: pulumi.Output<string> | string }[];
  platform: { family: string; architecture: 'amd64' | 'arm64' };
  serviceContainerPort: number;
  healthCheckPath: string;
  ecsClusterArn: pulumi.Output<string> | string;
  cloudStorageClusterName: pulumi.Output<string> | string;
  secretKeyArns: (pulumi.Output<string> | string)[];
};

export class CalendarService extends pulumi.ComponentResource {
  public role: aws.iam.Role;
  public ecr: awsx.ecr.Repository;
  public serviceSg: aws.ec2.SecurityGroup;
  public domain: string;
  public tags: { [key: string]: string };
  public targetGroup: aws.lb.TargetGroup;
  public service: awsx.ecs.FargateService;
  public cloudStorageClusterName: pulumi.Output<string> | string;

  constructor(
    name: string,
    {
      calendarBackfillQueueArn,
      linkManagerQueueArn,
      vpc,
      tags,
      platform,
      serviceContainerPort,
      healthCheckPath,
      ecsClusterArn,
      containerEnvVars,
      cloudStorageClusterName,
      secretKeyArns,
    }: CreateCalendarServiceArgs,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('my:components:CalendarService', name, {}, opts);
    this.domain = `https://${
      stack === 'prod' ? '' : `${stack}-`
    }gateway.${BASE_DOMAIN}/calendar`;
    this.tags = tags;
    this.cloudStorageClusterName = cloudStorageClusterName;

    const secretsManagerPolicy = new aws.iam.Policy(
      `${BASE_NAME}-secrets-manager-policy`,
      {
        name: `${BASE_NAME}-secrets-manager-policy-${stack}`,
        policy: {
          Version: '2012-10-17',
          Statement: [
            {
              Action: [
                'secretsmanager:GetSecretValue',
                'secretsmanager:DescribeSecret',
              ],
              Resource: [...secretKeyArns],
              Effect: 'Allow',
            },
          ],
        },
        tags: this.tags,
      },
      { parent: this }
    );

    const queuePolicy = new aws.iam.Policy(
      `${BASE_NAME}-sqs-policy`,
      {
        name: `${BASE_NAME}-sqs-policy-${stack}`,
        policy: {
          Version: '2012-10-17',
          Statement: [
            {
              Action: [
                'sqs:SendMessage',
                'sqs:ReceiveMessage',
                'sqs:DeleteMessage',
              ],
              Resource: [pulumi.interpolate`${calendarBackfillQueueArn}`],
              Effect: 'Allow',
            },
            {
              Action: ['sqs:SendMessage'],
              Resource: [pulumi.interpolate`${linkManagerQueueArn}`],
              Effect: 'Allow',
            },
          ],
        },
        tags: this.tags,
      },
      { parent: this }
    );

    this.role = new aws.iam.Role(
      `${BASE_NAME}-role`,
      {
        name: `${BASE_NAME}-role-${stack}`,
        assumeRolePolicy: {
          Version: '2012-10-17',
          Statement: [
            {
              Action: 'sts:AssumeRole',
              Principal: {
                Service: 'ecs-tasks.amazonaws.com',
              },
              Effect: 'Allow',
              Sid: '',
            },
          ],
        },
        tags: this.tags,
        managedPolicyArns: [
          secretsManagerPolicy.arn,
          queuePolicy.arn,
          getKafkaClusterPolicy(),
        ],
      },
      { parent: this }
    );

    // ecr image
    const image = new EcrImage(
      `${BASE_NAME}-ecr-image-${stack}`,
      {
        repositoryId: `${BASE_NAME}-ecr-${stack}`,
        repositoryName: `${BASE_NAME}-${stack}`,
        imageId: `${BASE_NAME}-image-${stack}`,
        imagePath: REPO_ROOT,
        dockerfile: 'docker/Dockerfile',
        platform,
        buildArgs: {
          SERVICE_NAME: 'calendar_service',
        },
        tags: this.tags,
      },
      { parent: this }
    );
    this.ecr = image.ecr;

    // Security groups
    this.serviceSg = this.initializeSecurityGroups({ vpcId: vpc.vpcId });

    const gatewayTargetGroup = new ServiceTargetGroup(
      `${stack}-${BASE_NAME}`,
      {
        tags: this.tags,
        listenerArn: gatewayLoadBalancer.httpsListenerArn,
        vpcId: vpc.vpcId,
        containerPort: serviceContainerPort,
        service: GatewayService.CALENDAR_SERVICE,
        healthCheckPath,
        // calendar-service owns `/calendar` on the shared gateway listener
        // (GatewayService.CALENDAR_SERVICE, priority 140) — see
        // infra/packages/shared/src/gateway_priorities.ts.
        pathPatterns: ['/calendar', '/calendar/*'],
        serviceSecurityGroupId: this.serviceSg.id,
        albSecurityGroupId: gatewayLoadBalancer.albSecurityGroupId,
      },
      { parent: this }
    );

    this.targetGroup = gatewayTargetGroup.target_group;

    // The internal gRPC API: TLS passes through to the tasks, which check
    // each caller's certificate.
    const rpc = new InternalRpcLoadBalancer(
      `calendar-rpc-${stack}`,
      {
        vpcId: vpc.vpcId,
        subnetIds: vpc.privateSubnetIds,
        dnsName:
          stack === 'prod'
            ? 'calendar-rpc.internal.macro.com'
            : 'calendar-rpc.dev.internal.macro.com',
        port: RPC_PORT,
        targetSecurityGroupId: this.serviceSg.id,
        callerSecurityGroups: Object.fromEntries(
          ['cloud-storage-service', 'agent-harness-service'].map((caller) => [
            caller,
            aws.ec2.getSecurityGroupOutput({
              vpcId: vpc.vpcId,
              name: `${caller}-sg-${stack}`,
            }).id,
          ])
        ),
        tags: this.tags,
      },
      { parent: this }
    );
    // Register only once the deployed image opens the RPC port. ECS would
    // otherwise roll back a healthy REST deployment on failed NLB checks.
    const registerRpcTargets =
      config.getBoolean('register_rpc_targets') ?? false;

    const dopplerEcsEnvironment = new DopplerEcsEnvironment(
      BASE_NAME,
      { tags: this.tags },
      { parent: this }
    );

    // Fargate Service
    const service = new awsx.ecs.FargateService(
      `${BASE_NAME}`,
      {
        tags,
        cluster: ecsClusterArn,
        networkConfiguration: {
          subnets: vpc.privateSubnetIds,
          securityGroups: [this.serviceSg.id],
        },
        continueBeforeSteadyState: DEFAULT_CONTINUE_BEFORE_STEADY_STATE,
        deploymentCircuitBreaker: {
          enable: true,
          rollback: true,
        },
        // Register tasks with the shared gateway, and with the RPC load
        // balancer once the deployed image opens the RPC port (2/5 TGs).
        loadBalancers: [
          {
            targetGroupArn: gatewayTargetGroup.target_group.arn,
            containerName: 'service',
            containerPort: serviceContainerPort,
          },
          ...(registerRpcTargets
            ? [
                {
                  targetGroupArn: rpc.targetGroup.arn,
                  containerName: 'service',
                  containerPort: RPC_PORT,
                },
              ]
            : []),
        ],
        taskDefinitionArgs: {
          // Fargate sizes a task from reservations: 1 GB in dev, 2 GB in prod.
          // Dev always runs Alloy, and 1 GB leaves it too little room: the
          // service and Alloy have 512 MiB limits there, and prod's Datadog
          // agent and FireLens have used 213 MiB resident.
          cpu: stack === 'prod' ? '1024' : '512',
          memory: '2048',
          taskRole: {
            roleArn: this.role.arn,
          },
          executionRole: {
            roleArn: dopplerEcsEnvironment.executionRole.arn,
          },
          containers: withTelemetry(
            BASE_NAME,
            {
              service: {
                name: 'service',
                image: image.image.imageUri,
                // Coordinate with the internal RPC server drain and event
                // broker drain (25 s + 10 s <= 40 s).
                stopTimeout: INTERNAL_RPC_STOP_TIMEOUT_SECONDS,
                cpu: stack === 'prod' ? 1024 : 512,
                memory: stack === 'prod' ? 1024 : 512,
                environment: [
                  ...containerEnvVars,
                  versionEnvironment(image.image.imageUri),
                  {
                    name: 'BASE_URL',
                    value: this.domain,
                  },
                  {
                    name: 'RUST_BACKTRACE',
                    value: '1',
                  },
                ],
                secrets: [...dopplerEcsEnvironment.containerSecrets],
                logConfiguration: {
                  logDriver: 'awsfirelens',
                  options: {
                    Name: 'datadog',
                    Host: 'http-intake.logs.us5.datadoghq.com',
                    apikey: DATADOG_API_KEY,
                    dd_service: 'calendar-service',
                    dd_source: 'fargate',
                    dd_tags: `project:cloudstorage, env:${stack}`,
                    provider: 'ecs',
                  },
                },
                portMappings: [
                  {
                    appProtocol: 'http',
                    name: `${BASE_NAME}-tcp-${stack}`,
                    hostPort: serviceContainerPort,
                    containerPort: serviceContainerPort,
                    targetGroup: this.targetGroup,
                  },
                  { containerPort: RPC_PORT },
                ],
              },
            },
            {
              logRouter: { stopTimeout: INTERNAL_RPC_STOP_TIMEOUT_SECONDS },
              datadogAgent: { stopTimeout: INTERNAL_RPC_STOP_TIMEOUT_SECONDS },
            }
          ),
          runtimePlatform: {
            operatingSystemFamily: `${platform.family.toUpperCase()}`,
            cpuArchitecture: `${
              platform.architecture === 'amd64'
                ? 'X86_64'
                : platform.architecture.toUpperCase()
            }`,
          },
        },
        desiredCount: 1,
      },
      {
        parent: this,
        // ECS refuses a service whose target group is not yet associated with
        // a load balancer; it is the listener rule / listener that creates
        // that association.
        dependsOn: [gatewayTargetGroup.listener_rule, rpc.listener],
      }
    );
    this.service = service;

    // auto-scaling and alarm notifications
    this.setupAutoScaling({
      gatewayAlbArnSuffix: gatewayLoadBalancer.albArnSuffix,
      gatewayTargetGroup: gatewayTargetGroup.target_group,
    });
    this.setupServiceAlarms();
  }

  initializeSecurityGroups({
    vpcId,
  }: {
    vpcId: pulumi.Output<string> | string;
  }) {
    const serviceSg = new aws.ec2.SecurityGroup(
      `${BASE_NAME}-sg-${stack}`,
      {
        name: `${BASE_NAME}-sg-${stack}`,
        vpcId,
        description: `${BASE_NAME} security group that is attached directly to the service`,
        tags: this.tags,
      },
      { parent: this }
    );

    new aws.vpc.SecurityGroupEgressRule(
      `${BASE_NAME}-all-out`,
      {
        securityGroupId: serviceSg.id,
        description: 'Allow all outbound',
        cidrIpv4: '0.0.0.0/0',
        ipProtocol: '-1',
        tags: this.tags,
      },
      { parent: this }
    );

    return serviceSg;
  }

  setupAutoScaling({
    gatewayAlbArnSuffix,
    gatewayTargetGroup,
  }: {
    gatewayAlbArnSuffix: pulumi.Output<string>;
    gatewayTargetGroup: aws.lb.TargetGroup;
  }) {
    if (!this.service) return;

    const serviceScalableTarget = new aws.appautoscaling.Target(
      `${BASE_NAME}-service-scalable-target-${stack}`,
      {
        maxCapacity: stack === 'prod' ? 3 : 2,
        minCapacity: 1,
        resourceId: pulumi.interpolate`service/${this.cloudStorageClusterName}/${this.service.service.name}`,
        scalableDimension: 'ecs:service:DesiredCount',
        serviceNamespace: 'ecs',
        tags: this.tags,
      },
      { parent: this }
    );

    const resourceLabel = pulumi.interpolate`${gatewayAlbArnSuffix}/${gatewayTargetGroup.arnSuffix}`;

    // Create an Auto Scaling policy for request count.
    new aws.appautoscaling.Policy(
      `${BASE_NAME}-scaling-policy-request-count-${stack}`,
      {
        policyType: 'TargetTrackingScaling',
        resourceId: serviceScalableTarget.resourceId,
        scalableDimension: serviceScalableTarget.scalableDimension,
        serviceNamespace: serviceScalableTarget.serviceNamespace,
        targetTrackingScalingPolicyConfiguration: {
          targetValue: 1000,
          predefinedMetricSpecification: {
            predefinedMetricType: 'ALBRequestCountPerTarget',
            resourceLabel,
          },
          scaleInCooldown: 60,
          scaleOutCooldown: 120,
        },
      },
      { parent: this }
    );

    // Create an Auto Scaling policy for CPU utilization.
    new aws.appautoscaling.Policy(
      `${BASE_NAME}-scaling-policy-cpu-${stack}`,
      {
        policyType: 'TargetTrackingScaling',
        resourceId: serviceScalableTarget.resourceId,
        scalableDimension: serviceScalableTarget.scalableDimension,
        serviceNamespace: serviceScalableTarget.serviceNamespace,
        targetTrackingScalingPolicyConfiguration: {
          targetValue: 70.0,
          predefinedMetricSpecification: {
            predefinedMetricType: 'ECSServiceAverageCPUUtilization',
          },
          scaleInCooldown: 100,
          scaleOutCooldown: 300,
        },
      },
      { parent: this }
    );

    new aws.appautoscaling.Policy(
      `${BASE_NAME}-scaling-policy-memory-${stack}`,
      {
        policyType: 'TargetTrackingScaling',
        resourceId: serviceScalableTarget.resourceId,
        scalableDimension: serviceScalableTarget.scalableDimension,
        serviceNamespace: serviceScalableTarget.serviceNamespace,
        targetTrackingScalingPolicyConfiguration: {
          // A share of task memory: half of 70% in dev's 2 GB task keeps
          // scaling out at the 717 MiB it did at 1 GB, before the service's
          // 512 MiB limit there.
          targetValue: stack === 'prod' ? 70.0 : 35.0,
          predefinedMetricSpecification: {
            predefinedMetricType: 'ECSServiceAverageMemoryUtilization',
          },
          scaleInCooldown: 100,
          scaleOutCooldown: 300,
        },
      },
      { parent: this }
    );
  }

  setupServiceAlarms() {
    new EcsDeploymentFailureAlarm(
      `${BASE_NAME}-deployment-failure-alarm`,
      {
        serviceName: BASE_NAME,
        serviceArn: this.service.service.arn,
        tags: this.tags,
      },
      { parent: this }
    );

    new aws.cloudwatch.MetricAlarm(
      `${BASE_NAME}-high-cpu-alarm`,
      {
        name: `${BASE_NAME}-high-cpu-alarm-${stack}`,
        metricName: 'CPUUtilization',
        namespace: 'AWS/ECS',
        statistic: 'Average',
        period: 180,
        evaluationPeriods: 1,
        threshold: 80,
        comparisonOperator: 'GreaterThanThreshold',
        dimensions: {
          ClusterName: this.cloudStorageClusterName,
          ServiceName: this.service.service.name,
        },
        alarmDescription: `High CPU usage alarm for ${BASE_NAME} service.`,
        actionsEnabled: true,
        alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
        tags: this.tags,
      },
      { parent: this }
    );

    new aws.cloudwatch.MetricAlarm(
      `${BASE_NAME}-high-mem-alarm`,
      {
        name: `${BASE_NAME}-high-mem-alarm-${stack}`,
        metricName: 'MemoryUtilization',
        namespace: 'AWS/ECS',
        statistic: 'Average',
        period: 180,
        evaluationPeriods: 1,
        threshold: 80,
        comparisonOperator: 'GreaterThanThreshold',
        dimensions: {
          ClusterName: this.cloudStorageClusterName,
          ServiceName: this.service.service.name,
        },
        alarmDescription: `High Memory usage alarm for ${BASE_NAME} service.`,
        actionsEnabled: true,
        alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
        tags: this.tags,
      },
      { parent: this }
    );

    new aws.cloudwatch.MetricAlarm(
      `${BASE_NAME}-http-5xx-alarm`,
      {
        name: `${BASE_NAME}-http-5xx-${stack}`,
        metricName: 'HTTPCode_Target_5XX_Count',
        namespace: 'AWS/ApplicationELB',
        statistic: 'Sum',
        period: 180,
        evaluationPeriods: 1,
        threshold: 25,
        comparisonOperator: 'GreaterThanOrEqualToThreshold',
        dimensions: {
          LoadBalancer: gatewayLoadBalancer.albArnSuffix,
          TargetGroup: this.targetGroup.arnSuffix,
        },
        alarmDescription: `High HTTP 5XX count alarm for ${BASE_NAME} gateway target group.`,
        actionsEnabled: true,
        alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
        tags: this.tags,
      },
      { parent: this }
    );
  }
}
