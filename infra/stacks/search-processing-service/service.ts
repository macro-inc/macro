import * as path from 'node:path';
import * as aws from '@pulumi/aws';
import * as awsx from '@pulumi/awsx';
import * as command from '@pulumi/command';
import * as pulumi from '@pulumi/pulumi';
import {
  DATADOG_API_KEY,
  DEFAULT_CONTINUE_BEFORE_STEADY_STATE,
  EcsDeploymentFailureAlarm,
  InternalRpcLoadBalancer,
  withTelemetry,
  ServiceTargetGroup,
} from '../../packages/resources';
import { EcrImage } from '../../packages/service';
import {
  BASE_DOMAIN,
  CLOUD_TRAIL_SNS_TOPIC_ARN,
  stack,
  DopplerEcsEnvironment,
  getGatewayAlb,
  GatewayService,
} from '../../packages/shared';

const gatewayLoadBalancer = getGatewayAlb();

// NOTE: the BASE_NAME for sps does not match the pulumi project name so do not change
const BASE_NAME = 'search-processing';
const RPC_PORT = 8446;
const REPO_ROOT = '../../..';
// A deploy sets the desired count: keep production at three tasks, so a deploy
// or a scale-in does not leave the consumer behind the topics' retention;
// autoscaling adds tasks on CPU and on backlog age.
const MIN_TASKS = stack === 'prod' ? 3 : 1;
// Each task publishes the age of the oldest record it has not processed, per
// lane, as this metric (services/search_processing_service/src/outbound/
// cloudwatch_backlog.rs), with the dimensions `Environment` and `Lane`.
const BACKLOG_NAMESPACE = 'Macro/SearchProcessing';
const BACKLOG_METRIC = 'OldestPendingSeconds';
// Target age per lane, in seconds. The live backlog monitor warns at 30 s
// (infra/stacks/monitoring/monitors/search-freshness.ts), so scaling starts
// there; one slow event does not hold the maximum over it for the three
// minutes a scale-out needs. Email carries mailbox imports, so any email
// backlog over a minute scales out.
const BACKLOG_TARGETS = { live: 30, email: 60 } as const;
// The release that fences every email index write must not run a fenced task
// beside an old one, which writes without versions. Before its service update
// a command stops every old task (autoscaling suspended), and after it a
// second one restores the task count and resumes autoscaling
// (`email-fence/`). Their trigger is this fixed epoch, not the image, so they
// run once per stack and later deploys roll as usual. Retire them in a later
// release by deleting both commands and the scripts; deleting runs nothing.
const EMAIL_FENCE_EPOCH = 'email-write-fence-1';
const EMAIL_FENCE_TAG = 'email-write-fence';
const EMAIL_FENCE_SCRIPTS = path.join(__dirname, 'email-fence');

type Args = {
  clusterName: pulumi.Output<string> | string;
  ecsClusterArn: pulumi.Output<string> | string;
  documentStorageBucketArn: pulumi.Output<string> | string;
  vpc: {
    vpcId: pulumi.Output<string> | string;
    privateSubnetIds: pulumi.Output<string[]> | string[];
  };
  platform: { family: string; architecture: 'amd64' | 'arm64' };
  serviceContainerPort: number;
  rpcCallerSecurityGroupId?: pulumi.Input<string>;
  containerEnvVars?: { name: string; value: pulumi.Output<string> | string }[];
  healthCheckPath: string;
  searchEventQueueArn: pulumi.Output<string> | string;
  /// Extra managed policy ARNs to attach to the task role (e.g. DynamoDB
  /// access for the backfill job registry).
  extraManagedPolicyArns?: pulumi.Output<string>[];
  tags: { [key: string]: string };
};

export class SearchProcessingService extends pulumi.ComponentResource {
  public role: aws.iam.Role;
  public ecr: awsx.ecr.Repository;
  public serviceSg: aws.ec2.SecurityGroup;
  public targetGroup: aws.lb.TargetGroup;
  public service: awsx.ecs.FargateService;
  public domain: string;
  public clusterName: pulumi.Output<string> | string;
  public tags: { [key: string]: string };

  constructor(
    name: string,
    {
      ecsClusterArn,
      documentStorageBucketArn,
      vpc,
      platform,
      serviceContainerPort,
      rpcCallerSecurityGroupId,
      healthCheckPath,
      containerEnvVars,
      clusterName,
      tags,
      searchEventQueueArn,
      extraManagedPolicyArns = [],
    }: Args,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('my:components:Service', name, {}, opts);
    this.tags = tags;

    this.clusterName = clusterName;

    this.domain = `https://${
      stack === 'prod' ? '' : `${stack}-`
    }gateway.${BASE_DOMAIN}/search-processing`;

    // role
    const docStorageBucketPolicy = new aws.iam.Policy(
      `${BASE_NAME}-doc-storage-policy`,
      {
        name: `${BASE_NAME}-doc-storage-bucket-policy-${stack}`,
        policy: {
          Version: '2012-10-17',
          Statement: [
            {
              Action: ['s3:GetObject'],
              Resource: [
                documentStorageBucketArn,
                pulumi.interpolate`${documentStorageBucketArn}/*`,
              ],
              Effect: 'Allow',
            },
          ],
        },
        tags: this.tags,
      },
      { parent: this }
    );

    const backlogMetricPolicy = new aws.iam.Policy(
      `${BASE_NAME}-backlog-metric-policy`,
      {
        policy: {
          Version: '2012-10-17',
          Statement: [
            {
              Action: ['cloudwatch:PutMetricData'],
              Resource: '*',
              Effect: 'Allow',
              Condition: {
                StringEquals: { 'cloudwatch:namespace': BACKLOG_NAMESPACE },
              },
            },
          ],
        },
        tags: this.tags,
      },
      { parent: this }
    );

    const sqsPolicy = new aws.iam.Policy(
      `${BASE_NAME}-sqs-policy`,
      {
        policy: pulumi.output({
          Version: '2012-10-17',
          Statement: [
            {
              Action: ['sqs:*'],
              Resource: [searchEventQueueArn],
              Effect: 'Allow',
            },
          ],
        }),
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
          docStorageBucketPolicy.arn,
          sqsPolicy.arn,
          backlogMetricPolicy.arn,
          ...extraManagedPolicyArns,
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
        dockerfile: 'docker/Dockerfile.search_processing_service',
        platform,
        buildArgs: {
          SERVICE_NAME: 'search_processing_service',
        },
        tags: this.tags,
      },
      { parent: this }
    );
    this.ecr = image.ecr;

    // sg
    this.serviceSg = this.initializeSecurityGroups({ vpcId: vpc.vpcId });

    const gatewayTargetGroup = new ServiceTargetGroup(
      `${stack}-${BASE_NAME}`,
      {
        tags: this.tags,
        listenerArn: gatewayLoadBalancer.httpsListenerArn,
        vpcId: vpc.vpcId,
        containerPort: serviceContainerPort,
        service: GatewayService.SEARCH_PROCESSING_SERVICE,
        healthCheckPath,
        pathPatterns: ['/search-processing', '/search-processing/*'],
        serviceSecurityGroupId: this.serviceSg.id,
        albSecurityGroupId: gatewayLoadBalancer.albSecurityGroupId,
      },
      { parent: this }
    );

    this.targetGroup = gatewayTargetGroup.target_group;
    const rpc = rpcCallerSecurityGroupId
      ? new InternalRpcLoadBalancer(
          `sps-rpc-${stack}`,
          {
            vpcId: vpc.vpcId,
            subnetIds: vpc.privateSubnetIds,
            dnsName:
              stack === 'prod'
                ? 'search-processing-rpc.internal.macro.com'
                : 'search-processing-rpc.dev.internal.macro.com',
            port: RPC_PORT,
            targetSecurityGroupId: this.serviceSg.id,
            callerSecurityGroups: {
              'slack-import-worker': rpcCallerSecurityGroupId,
            },
            tags,
          },
          { parent: this }
        )
      : undefined;

    const dopplerEcsEnvironment = new DopplerEcsEnvironment(
      pulumi.getProject(),
      { tags: this.tags },
      { parent: this }
    );

    const region = aws.config.requireRegion();
    const stopForEmailFence = new command.local.Command(
      `${BASE_NAME}-stop-for-email-fence`,
      {
        create: `bash ${path.join(EMAIL_FENCE_SCRIPTS, 'stop-old-tasks.sh')}`,
        environment: {
          CLUSTER: ecsClusterArn,
          SERVICE_PREFIX: `${BASE_NAME}-`,
          AWS_REGION: region,
        },
        triggers: [EMAIL_FENCE_EPOCH],
      },
      { parent: this }
    );

    // service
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
        loadBalancers: [
          {
            targetGroupArn: gatewayTargetGroup.target_group.arn,
            containerName: 'service',
            containerPort: serviceContainerPort,
          },
          ...(rpc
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
          // Marks a task definition whose code fences email writes;
          // `email-fence/resume-after-fence.sh` raises the task count only
          // for a service that runs one.
          tags: { ...tags, [EMAIL_FENCE_TAG]: EMAIL_FENCE_EPOCH },
          taskRole: {
            roleArn: this.role.arn,
          },
          executionRole: {
            roleArn: dopplerEcsEnvironment.executionRole.arn,
          },
          containers: withTelemetry(BASE_NAME, {
            service: {
              name: BASE_NAME,
              image: image.image.imageUri,
              // Budget for the RPC admission drain and the event broker drain.
              stopTimeout: 20,
              cpu: stack === 'prod' ? 2048 : 512,
              memory: stack === 'prod' ? 6000 : 1024,
              environment: [
                { name: 'BASE_URL', value: this.domain },
                ...(containerEnvVars ?? []),
              ],
              secrets: [...dopplerEcsEnvironment.containerSecrets],
              logConfiguration: {
                logDriver: 'awsfirelens',
                options: {
                  Name: 'datadog',
                  Host: 'http-intake.logs.us5.datadoghq.com',
                  apikey: DATADOG_API_KEY,
                  dd_service: 'search-processing-service',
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
                ...(rpc
                  ? [
                      {
                        name: `${BASE_NAME}-rpc-${stack}`,
                        hostPort: RPC_PORT,
                        containerPort: RPC_PORT,
                      },
                    ]
                  : []),
              ],
            },
          }),
          runtimePlatform: {
            operatingSystemFamily: `${platform.family.toUpperCase()}`,
            cpuArchitecture: `${
              platform.architecture === 'amd64'
                ? 'X86_64'
                : platform.architecture.toUpperCase()
            }`,
          },
        },
        desiredCount: MIN_TASKS,
      },
      {
        parent: this,
        // ECS refuses a service whose target group is not yet associated with
        // a load balancer; it is the listener rule that creates that
        // association
        dependsOn: [
          gatewayTargetGroup.listener_rule,
          stopForEmailFence,
          ...(rpc ? [rpc.listener] : []),
        ],
      }
    );

    this.service = service;

    const scalableTarget = this.setupAutoScaling({
      gatewayAlbArnSuffix: gatewayLoadBalancer.albArnSuffix,
      gatewayTargetGroup: gatewayTargetGroup.target_group,
    });

    new command.local.Command(
      `${BASE_NAME}-resume-after-email-fence`,
      {
        create: `bash ${path.join(EMAIL_FENCE_SCRIPTS, 'resume-after-fence.sh')}`,
        environment: {
          CLUSTER: ecsClusterArn,
          SERVICE: service.service.name,
          MIN_TASKS: `${MIN_TASKS}`,
          EMAIL_FENCE_TAG,
          EMAIL_FENCE_EPOCH,
          AWS_REGION: region,
        },
        triggers: [EMAIL_FENCE_EPOCH],
      },
      {
        parent: this,
        dependsOn: [service, ...(scalableTarget ? [scalableTarget] : [])],
      }
    );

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
        maxCapacity: stack === 'prod' ? 10 : 3,
        minCapacity: MIN_TASKS,
        resourceId: pulumi.interpolate`service/${this.clusterName}/${this.service.service.name}`,
        scalableDimension: 'ecs:service:DesiredCount',
        serviceNamespace: 'ecs',
        tags: this.tags,
      },
      { parent: this }
    );

    const resourceLabel = pulumi.interpolate`${gatewayAlbArnSuffix}/${gatewayTargetGroup.arnSuffix}`;

    new aws.appautoscaling.Policy(
      `${BASE_NAME}-scaling-policy-request-count-${stack}`,
      {
        policyType: 'TargetTrackingScaling',
        resourceId: serviceScalableTarget.resourceId,
        scalableDimension: serviceScalableTarget.scalableDimension,
        serviceNamespace: serviceScalableTarget.serviceNamespace,
        targetTrackingScalingPolicyConfiguration: {
          targetValue: 1000, // TODO: play with this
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

    // CPU still adds tasks for the SQS backfill and replay workers, which run
    // in the same tasks. Kafka is judged on how far behind the consumer is: a
    // consumer stalled behind a backlog is idle, and CPU alone once took it to
    // one task with millions of events waiting. Target tracking scales in only
    // when every policy agrees, so either lane's backlog keeps the tasks.
    new aws.appautoscaling.Policy(
      `${BASE_NAME}-scaling-policy-cpu-${stack}`,
      {
        policyType: 'TargetTrackingScaling',
        resourceId: serviceScalableTarget.resourceId,
        scalableDimension: serviceScalableTarget.scalableDimension,
        serviceNamespace: serviceScalableTarget.serviceNamespace,
        targetTrackingScalingPolicyConfiguration: {
          targetValue: 60.0,
          predefinedMetricSpecification: {
            predefinedMetricType: 'ECSServiceAverageCPUUtilization',
          },
          scaleInCooldown: 100,
          scaleOutCooldown: 300,
        },
      },
      { parent: this }
    );

    for (const [lane, targetValue] of Object.entries(BACKLOG_TARGETS)) {
      new aws.appautoscaling.Policy(
        `${BASE_NAME}-scaling-policy-${lane}-backlog-${stack}`,
        {
          policyType: 'TargetTrackingScaling',
          resourceId: serviceScalableTarget.resourceId,
          scalableDimension: serviceScalableTarget.scalableDimension,
          serviceNamespace: serviceScalableTarget.serviceNamespace,
          targetTrackingScalingPolicyConfiguration: {
            targetValue,
            customizedMetricSpecification: {
              namespace: BACKLOG_NAMESPACE,
              metricName: BACKLOG_METRIC,
              dimensions: [
                { name: 'Environment', value: stack },
                { name: 'Lane', value: lane },
              ],
              statistic: 'Maximum',
              unit: 'Seconds',
            },
            scaleInCooldown: 300,
            scaleOutCooldown: 60,
          },
        },
        { parent: this }
      );
    }

    new aws.appautoscaling.Policy(
      `${BASE_NAME}-scaling-policy-memory-${stack}`,
      {
        policyType: 'TargetTrackingScaling',
        resourceId: serviceScalableTarget.resourceId,
        scalableDimension: serviceScalableTarget.scalableDimension,
        serviceNamespace: serviceScalableTarget.serviceNamespace,
        targetTrackingScalingPolicyConfiguration: {
          targetValue: 60.0,
          predefinedMetricSpecification: {
            predefinedMetricType: 'ECSServiceAverageMemoryUtilization',
          },
          scaleInCooldown: 100,
          scaleOutCooldown: 300,
        },
      },
      { parent: this }
    );

    return serviceScalableTarget;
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
          ClusterName: this.clusterName,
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
          ClusterName: this.clusterName,
          ServiceName: this.service.service.name,
        },
        alarmDescription: `High Memory usage alarm for ${BASE_NAME} service.`,
        actionsEnabled: true,
        alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
        tags: this.tags,
      },
      { parent: this }
    );
  }
}
