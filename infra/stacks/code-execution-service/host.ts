import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { ALLOY_IMAGE, InternalRpcLoadBalancer } from '../../packages/resources';
import { EcrImage } from '../../packages/service';
import { CLOUD_TRAIL_SNS_TOPIC_ARN, stack } from '../../packages/shared';
import {
  HEALTH_PORT,
  RPC_PORT,
  renderUserData,
  STOP_TIMEOUT_SECONDS,
} from './user_data';

const BASE_NAME = pulumi.getProject();
const REPO_ROOT = '../../..';
const ROOT_VOLUME_GIB = 30;
const LOG_RETENTION_DAYS = 30;
/** The only service whose callers may reach the RPC port. */
const CALLER = 'agent-harness-service';
/** The ingest-only Grafana token (`grafana_telemetry.ts`). */
const TELEMETRY_TOKEN_SECRET_ID = 'observability/dev-ingest';

export type CodeExecutionHostsArgs = {
  vpcId: string;
  privateSubnetIds: string[];
  /** Pinned Amazon Linux 2023 (kernel 6.12, x86_64) AMI. */
  amiId: string;
  instanceType: string;
  /** Hosts in service; the group may double it during an instance refresh. */
  desired: number;
  tags: Record<string, string>;
};

/**
 * The code execution service's hosts: an Auto Scaling group of EC2 instances
 * that run the service's container under plain Docker (not ECS: the sandbox
 * needs user namespaces, its own seccomp and a writable cgroup, which Fargate
 * forbids and ECS can't configure), behind an internal NLB that only the agent
 * harness's security group may reach.
 *
 * Nothing on a host is worth stealing: its role can pull the image, write its
 * logs and read exactly two secrets (the service's Doppler config, holding
 * only its own RPC leaf, and the ingest-only telemetry token). No SSM, no SSH.
 */
export class CodeExecutionHosts extends pulumi.ComponentResource {
  readonly autoScalingGroup: aws.autoscaling.Group;
  readonly hostSecurityGroupId: pulumi.Output<string>;
  readonly logGroupName: pulumi.Output<string>;
  readonly repositoryUrl: pulumi.Output<string>;

  constructor(
    name: string,
    args: CodeExecutionHostsArgs,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('my:components:CodeExecutionHosts', name, {}, opts);
    const parent = { parent: this };
    const { vpcId, privateSubnetIds, tags } = args;

    const image = new EcrImage(
      `${BASE_NAME}-image`,
      {
        repositoryId: `${BASE_NAME}-ecr`,
        repositoryName: `${BASE_NAME}-${stack}`,
        imageId: `${BASE_NAME}-image-${stack}`,
        imagePath: REPO_ROOT,
        dockerfile: 'docker/Dockerfile',
        platform: { family: 'linux', architecture: 'amd64' },
        buildArgs: { SERVICE_NAME: 'code_execution_service' },
        tags,
      },
      parent
    );
    this.repositoryUrl = image.ecr.url;

    const logGroup = new aws.cloudwatch.LogGroup(
      `${BASE_NAME}-logs`,
      {
        name: `/macro/${BASE_NAME}/${stack}`,
        retentionInDays: LOG_RETENTION_DAYS,
        tags,
      },
      parent
    );
    this.logGroupName = logGroup.name;

    // --- Network ----------------------------------------------------------------

    const vpc = aws.ec2.getVpcOutput({ id: vpcId });
    const hostSecurityGroup = new aws.ec2.SecurityGroup(
      `${BASE_NAME}-host-sg`,
      {
        name: `${BASE_NAME}-host-sg-${stack}`,
        vpcId,
        description: 'Code execution hosts: NLB in, HTTPS and DNS out',
        tags,
      },
      parent
    );
    this.hostSecurityGroupId = hostSecurityGroup.id;
    // SDK hosts sit behind the public gateway, and the module and npm proxies,
    // ECR, Secrets Manager, CloudWatch and the OTLP ingest are all public
    // endpoints. Nothing in the VPC admits this group, so it reaches none of
    // the VPC's services.
    for (const port of [443, 80]) {
      new aws.vpc.SecurityGroupEgressRule(
        `${BASE_NAME}-host-out-${port}`,
        {
          securityGroupId: hostSecurityGroup.id,
          ipProtocol: 'tcp',
          fromPort: port,
          toPort: port,
          cidrIpv4: '0.0.0.0/0',
          tags,
        },
        parent
      );
    }
    for (const ipProtocol of ['udp', 'tcp']) {
      new aws.vpc.SecurityGroupEgressRule(
        `${BASE_NAME}-host-dns-${ipProtocol}`,
        {
          securityGroupId: hostSecurityGroup.id,
          ipProtocol,
          fromPort: 53,
          toPort: 53,
          cidrIpv4: vpc.cidrBlock,
          tags,
        },
        parent
      );
    }

    const rpc = new InternalRpcLoadBalancer(
      // Short: AWS names the target group after it, plus a dash and seven
      // random characters, in at most 32.
      `cx-rpc-${stack}`,
      {
        vpcId,
        subnetIds: privateSubnetIds,
        dnsName:
          stack === 'prod'
            ? 'code-execution-rpc.internal.macro.com'
            : 'code-execution-rpc.dev.internal.macro.com',
        port: RPC_PORT,
        targetType: 'instance',
        healthCheck: {
          protocol: 'HTTP',
          port: String(HEALTH_PORT),
          path: '/health',
          healthyThreshold: 2,
          unhealthyThreshold: 2,
          interval: 10,
        },
        // Outlasts the container's stop timeout, so a draining host finishes
        // its runs before the NLB cuts their connections.
        deregistrationDelaySeconds: STOP_TIMEOUT_SECONDS + 10,
        targetSecurityGroupId: hostSecurityGroup.id,
        callerSecurityGroups: {
          [CALLER]: aws.ec2.getSecurityGroupOutput({
            vpcId,
            name: `${CALLER}-sg-${stack}`,
          }).id,
        },
        tags,
      },
      parent
    );
    const healthIngress = new aws.vpc.SecurityGroupIngressRule(
      `${BASE_NAME}-health-from-nlb`,
      {
        securityGroupId: hostSecurityGroup.id,
        referencedSecurityGroupId: rpc.securityGroupId,
        ipProtocol: 'tcp',
        fromPort: HEALTH_PORT,
        toPort: HEALTH_PORT,
        tags,
      },
      parent
    );
    new aws.vpc.SecurityGroupEgressRule(
      `${BASE_NAME}-nlb-health-out`,
      {
        securityGroupId: rpc.securityGroupId,
        referencedSecurityGroupId: hostSecurityGroup.id,
        ipProtocol: 'tcp',
        fromPort: HEALTH_PORT,
        toPort: HEALTH_PORT,
        tags,
      },
      parent
    );

    // --- Identity ---------------------------------------------------------------

    const dopplerSecretId = `/doppler-sync/${BASE_NAME}/${stack}/doppler`;
    // The Doppler sync makes this secret once the deploy's platform stacks
    // (`doppler-projects`) have run, so it is named by its ARN pattern (AWS
    // appends six random characters) rather than looked up: the stack
    // previews and deploys in the same run that first creates it.
    const dopplerSecretArn = pulumi.interpolate`arn:aws:secretsmanager:${
      aws.config.region ?? 'us-east-1'
    }:${aws.getCallerIdentityOutput().accountId}:secret:${dopplerSecretId}-??????`;
    const telemetryTokenArn = aws.secretsmanager.getSecretOutput({
      name: TELEMETRY_TOKEN_SECRET_ID,
    }).arn;

    const role = new aws.iam.Role(
      `${BASE_NAME}-host-role`,
      {
        name: `${BASE_NAME}-host-role-${stack}`,
        assumeRolePolicy: aws.iam.assumeRolePolicyForPrincipal({
          Service: 'ec2.amazonaws.com',
        }),
        tags,
      },
      parent
    );
    const rolePolicy = new aws.iam.RolePolicy(
      `${BASE_NAME}-host-policy`,
      {
        role: role.id,
        policy: pulumi.jsonStringify({
          Version: '2012-10-17',
          Statement: [
            {
              Sid: 'EcrLogin',
              Effect: 'Allow',
              Action: ['ecr:GetAuthorizationToken'],
              Resource: '*',
            },
            {
              Sid: 'PullImage',
              Effect: 'Allow',
              Action: [
                'ecr:BatchGetImage',
                'ecr:GetDownloadUrlForLayer',
                'ecr:BatchCheckLayerAvailability',
              ],
              Resource: image.ecr.repository.arn,
            },
            {
              Sid: 'WriteLogs',
              Effect: 'Allow',
              Action: ['logs:CreateLogStream', 'logs:PutLogEvents'],
              Resource: pulumi.interpolate`${logGroup.arn}:*`,
            },
            {
              // Both use the account's default Secrets Manager key, so no
              // kms:Decrypt grant is needed.
              Sid: 'ReadSecrets',
              Effect: 'Allow',
              Action: ['secretsmanager:GetSecretValue'],
              Resource: [dopplerSecretArn, telemetryTokenArn],
            },
          ],
        }),
      },
      parent
    );
    const instanceProfile = new aws.iam.InstanceProfile(
      `${BASE_NAME}-host-profile`,
      { name: `${BASE_NAME}-host-${stack}`, role: role.name, tags },
      parent
    );

    // --- Hosts ------------------------------------------------------------------

    const alloyConfig = readFileSync(
      join(__dirname, 'host-telemetry.alloy'),
      'utf8'
    );
    const userData = pulumi
      .all([image.image.imageUri, logGroup.name])
      .apply(([imageUri, logGroupName]) =>
        Buffer.from(
          renderUserData({
            region: aws.config.region ?? 'us-east-1',
            stack,
            imageUri,
            logGroupName,
            dopplerSecretId,
            telemetryTokenSecretId: TELEMETRY_TOKEN_SECRET_ID,
            alloyImage: ALLOY_IMAGE,
            alloyConfig,
          })
        ).toString('base64')
      );
    const hostTags = { ...tags, Name: `${BASE_NAME}-${stack}` };
    const launchTemplate = new aws.ec2.LaunchTemplate(
      `${BASE_NAME}-host`,
      {
        name: `${BASE_NAME}-${stack}`,
        imageId: args.amiId,
        instanceType: args.instanceType,
        iamInstanceProfile: { arn: instanceProfile.arn },
        vpcSecurityGroupIds: [hostSecurityGroup.id],
        userData,
        // IMDSv2 only, one hop: a container (or an escaped sandbox) can't
        // reach the metadata service through Docker's network, and the
        // firewall in user data refuses every non-root uid on the host.
        metadataOptions: {
          httpEndpoint: 'enabled',
          httpTokens: 'required',
          httpPutResponseHopLimit: 1,
          instanceMetadataTags: 'disabled',
        },
        blockDeviceMappings: [
          {
            deviceName: '/dev/xvda',
            ebs: {
              volumeSize: ROOT_VOLUME_GIB,
              volumeType: 'gp3',
              encrypted: 'true',
              deleteOnTermination: 'true',
            },
          },
        ],
        tagSpecifications: [
          { resourceType: 'instance', tags: hostTags },
          { resourceType: 'volume', tags: hostTags },
        ],
        updateDefaultVersion: true,
        tags,
      },
      parent
    );

    this.autoScalingGroup = new aws.autoscaling.Group(
      `${BASE_NAME}-hosts`,
      {
        name: `${BASE_NAME}-${stack}`,
        minSize: args.desired,
        desiredCapacity: args.desired,
        maxSize: args.desired * 2,
        vpcZoneIdentifiers: privateSubnetIds,
        launchTemplate: {
          id: launchTemplate.id,
          version: launchTemplate.latestVersion.apply(String),
        },
        targetGroupArns: [rpc.targetGroup.arn],
        // A host whose service fails its self-test or stops answering is
        // replaced.
        healthCheckType: 'ELB',
        healthCheckGracePeriod: 300,
        // `pulumi up` returns only once this many hosts pass the target
        // group's health check (the service's self-test): the deploy runs
        // this stack before the harness, whose code mode needs it healthy
        // (`deploy_after` in .github/services-config.json).
        waitForElbCapacity: args.desired,
        waitForCapacityTimeout: '20m',
        // Every image is a new template version (its digest is in user
        // data), which rolls the hosts: new ones come up healthy before the
        // old ones go, and a failed roll reverts.
        instanceRefresh: {
          strategy: 'Rolling',
          preferences: {
            minHealthyPercentage: 100,
            maxHealthyPercentage: 200,
            instanceWarmup: '120',
            autoRollback: true,
          },
        },
        enabledMetrics: ['GroupInServiceInstances'],
        tags: Object.entries(hostTags).map(([key, value]) => ({
          key,
          value,
          propagateAtLaunch: false,
        })),
      },
      { parent: this, dependsOn: [rpc.listener, rolePolicy, healthIngress] }
    );

    new aws.cloudwatch.MetricAlarm(
      `${BASE_NAME}-healthy-hosts`,
      {
        name: `${BASE_NAME}-healthy-hosts-${stack}`,
        alarmDescription:
          'Fewer code execution hosts are healthy than the group wants: code mode runs fail or queue.',
        namespace: 'AWS/NetworkELB',
        metricName: 'HealthyHostCount',
        dimensions: {
          TargetGroup: rpc.targetGroup.arnSuffix,
          LoadBalancer: rpc.loadBalancerArnSuffix,
        },
        statistic: 'Minimum',
        period: 60,
        evaluationPeriods: 5,
        comparisonOperator: 'LessThanThreshold',
        threshold: args.desired,
        treatMissingData: 'breaching',
        alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
        okActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
        tags,
      },
      parent
    );

    this.registerOutputs({});
  }
}
