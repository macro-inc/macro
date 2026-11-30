import * as pulumi from '@pulumi/pulumi';
import * as aws from '@pulumi/aws';

// MSK broker listener port for IAM (SASL_SSL / OAUTHBEARER) auth.
const KAFKA_IAM_PORT = 9098;
// open-monitoring Prometheus exporter ports (enabled via openMonitoring below).
const JMX_EXPORTER_PORT = 11001;
const NODE_EXPORTER_PORT = 11002;
// Percent of a broker's data volume in use at which storage autoscaling grows
// it. MSK stops accepting writes on a broker at 90% and grows volumes in
// small steps with a cooldown of hours between them, so the target sits well
// below that.
const STORAGE_UTILIZATION_TARGET = 60;

export type TopicArgs = {
  // Name of topic
  name: string;
  // The number of partitions
  partitionCount: number;
  replicationFactor: number;
  // Stringified json of topic config
  configs: string;
};

type Args = {
  vpc: {
    vpcId: string;
    publicSubnetIds: string[];
    privateSubnetIds: string[];
  };
  // 3 brokers == 3 client subnets (one per AZ). numberOfBrokerNodes must stay a
  // multiple of clientSubnets.length.
  numberOfBrokerNodes: number;
  instanceType: string;
  // Starting EBS volume size per broker, in GiB. With `maxVolumeSize` set,
  // storage autoscaling owns the size after creation: grow it by raising
  // `maxVolumeSize`, or with `aws kafka update-broker-storage`.
  volumeSize: number;
  // Ceiling, in GiB, for storage autoscaling. When set, MSK grows every
  // broker's volume once data-log disk use passes
  // STORAGE_UTILIZATION_TARGET. Volumes never shrink.
  maxVolumeSize?: number;
  // Cluster-wide default log retention in hours, applied via the MSK
  // configuration's `log.retention.hours`. Individual topics can override this
  // at creation time with their own `retention.ms` / `retention.bytes`.
  // Defaults to 168h (7 days), which is Kafka's own default.
  retentionHours?: number;
  protect: boolean;
  // Topics to add to cluster
  topics: TopicArgs[];
  kafkaVersion: string;
  tags: { [key: string]: string };
};

/**
 * A Kafka Cluster
 * The name will become the name of the cluster
 */
export class KafkaCluster extends pulumi.ComponentResource {
  public tags: { [key: string]: string };
  public securityGroup: aws.ec2.SecurityGroup;
  public logGroup: aws.cloudwatch.LogGroup;
  public cluster: aws.msk.Cluster;
  public topics: Map<string, aws.msk.Topic>;
  public clientAccessPolicy: aws.iam.Policy;

  constructor(
    name: string,
    {
      vpc,
      numberOfBrokerNodes,
      instanceType,
      volumeSize,
      maxVolumeSize,
      retentionHours = 168,
      protect,
      topics,
      kafkaVersion,
      tags,
    }: Args,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('my:components:KafkaCluster', name, {}, opts);
    this.tags = {
      ...tags,
      cluster: name,
    };

    // The vpc package only hands us IDs, so look up the real CIDR rather than
    // hardcoding one. Ingress/egress are scoped to this so nothing outside the
    // VPC can reach the brokers.
    const vpcCidr = aws.ec2.getVpcOutput({ id: vpc.vpcId }).cidrBlock;

    this.securityGroup = new aws.ec2.SecurityGroup(
      'sg',
      {
        namePrefix: name,
        vpcId: vpc.vpcId,
        description: 'MSK Kafka cluster broker access restricted to the VPC',
        egress: [
          {
            protocol: '-1',
            fromPort: 0,
            toPort: 0,
            cidrBlocks: [vpcCidr],
            description: 'All traffic within the VPC only',
          },
        ],
        ingress: [
          {
            protocol: 'tcp',
            fromPort: KAFKA_IAM_PORT,
            toPort: KAFKA_IAM_PORT,
            cidrBlocks: [vpcCidr],
            description: 'Kafka IAM SASL_SSL clients within the VPC',
          },
          {
            // Inter-broker replication/coordination. Brokers share this SG, so a
            // self-referencing rule lets them talk to each other on any port without
            // widening exposure to the rest of the VPC.
            protocol: '-1',
            fromPort: 0,
            toPort: 0,
            self: true,
            description: 'Interbroker traffic',
          },
          {
            protocol: 'tcp',
            fromPort: JMX_EXPORTER_PORT,
            toPort: NODE_EXPORTER_PORT,
            cidrBlocks: [vpcCidr],
            description:
              'Prometheus scraping JMX + node exporter within the VPC',
          },
        ],
        tags: this.tags,
      },
      { parent: this }
    );

    this.logGroup = new aws.cloudwatch.LogGroup(
      'log-group',
      {
        namePrefix: name,
        retentionInDays: 7,
        tags: this.tags,
      },
      { parent: this }
    );

    // Cluster-wide Kafka server.properties. Retention defaults live here; add
    // any other broker-level defaults (e.g. min.insync.replicas,
    // default.replication.factor) to this block as the cluster grows.
    const configuration = new aws.msk.Configuration(
      'config',
      {
        name: `${name}-config`,
        serverProperties: `log.retention.hours=${retentionHours}\n`,
      },
      { parent: this }
    );

    this.cluster = new aws.msk.Cluster(
      `cluster`,
      {
        clusterName: name,
        kafkaVersion,
        numberOfBrokerNodes,
        configurationInfo: {
          arn: configuration.arn,
          revision: configuration.latestRevision,
        },
        brokerNodeGroupInfo: {
          instanceType,
          clientSubnets: [
            ...vpc.privateSubnetIds, // private subnets in AZs a, b and c
          ],
          storageInfo: {
            ebsStorageInfo: {
              volumeSize,
            },
          },
          securityGroups: [this.securityGroup.id],
        },
        // IAM authentication for in-VPC clients: no usernames/passwords or secrets to
        // manage. Clients authenticate with their IAM role via SASL/OAUTHBEARER and
        // connect on the bootstrapBrokersSaslIam endpoint (port 9098). publicAccess
        // defaults to DISABLED, and we are NOT using multi-VPC (vpcConnectivity)
        // since all clients live in this VPC.
        clientAuthentication: {
          sasl: { iam: true },
        },
        encryptionInfo: {
          encryptionInTransit: {
            clientBroker: 'TLS',
            inCluster: true,
          },
        },
        openMonitoring: {
          prometheus: {
            jmxExporter: {
              enabledInBroker: true,
            },
            nodeExporter: {
              enabledInBroker: true,
            },
          },
        },
        loggingInfo: {
          brokerLogs: {
            cloudwatchLogs: {
              enabled: true,
              logGroup: this.logGroup.name,
            },
          },
        },
        tags,
      },
      {
        protect,
        parent: this,
        // Autoscaling grows the volumes behind Pulumi's back, and MSK rejects
        // a shrink back to the declared size.
        ignoreChanges: maxVolumeSize
          ? ['brokerNodeGroupInfo.storageInfo.ebsStorageInfo.volumeSize']
          : [],
      }
    );

    if (maxVolumeSize) {
      const storageTarget = new aws.appautoscaling.Target(
        'storage-autoscaling-target',
        {
          serviceNamespace: 'kafka',
          scalableDimension: 'kafka:broker-storage:VolumeSize',
          resourceId: this.cluster.arn,
          // MSK ignores the floor: storage only scales out.
          minCapacity: 1,
          maxCapacity: maxVolumeSize,
        },
        { parent: this }
      );
      new aws.appautoscaling.Policy(
        'storage-autoscaling-policy',
        {
          name: `${name}-storage-autoscaling`,
          policyType: 'TargetTrackingScaling',
          serviceNamespace: storageTarget.serviceNamespace,
          scalableDimension: storageTarget.scalableDimension,
          resourceId: storageTarget.resourceId,
          targetTrackingScalingPolicyConfiguration: {
            predefinedMetricSpecification: {
              predefinedMetricType: 'KafkaBrokerStorageUtilization',
            },
            targetValue: STORAGE_UTILIZATION_TARGET,
            // Required by MSK: broker volumes cannot shrink.
            disableScaleIn: true,
          },
        },
        { parent: this }
      );
    }

    this.topics = new Map();
    for (const topic of topics) {
      this.topics.set(
        topic.name,
        new aws.msk.Topic(
          `${topic.name}-topic`,
          {
            name: topic.name,
            clusterArn: this.cluster.arn,
            partitionCount: topic.partitionCount,
            replicationFactor: topic.replicationFactor,
            configs: topic.configs,
          },
          { parent: this, dependsOn: [this.cluster] }
        )
      );
    }

    // MSK IAM resource ARNs are derived from the cluster ARN:
    //   arn:aws:kafka:REGION:ACCT:cluster/NAME/UUID → arn:aws:kafka:REGION:ACCT:topic/NAME/UUID/<topic>
    // so a trailing /* covers every topic (and group) on this cluster.
    const allTopicArns = this.cluster.arn.apply(
      (arn) => `${arn.replace(':cluster/', ':topic/')}/*`
    );
    const allGroupArns = this.cluster.arn.apply(
      (arn) => `${arn.replace(':cluster/', ':group/')}/*`
    );

    // Managed policy granting full client (producer + consumer) access to this
    // cluster and all of its topics and consumer groups. Attach it to the ECS
    // task role of any service that publishes or consumes events. Topic
    // management (create/alter/delete) is deliberately excluded — topics are
    // owned by this component.
    this.clientAccessPolicy = new aws.iam.Policy(
      'client-access-policy',
      {
        name: `${name}-client-access`,
        description: `Producer + consumer access to the ${name} Kafka cluster and all its topics and consumer groups`,
        policy: {
          Version: '2012-10-17',
          Statement: [
            {
              Sid: 'Cluster',
              Effect: 'Allow',
              Action: [
                'kafka-cluster:Connect',
                'kafka-cluster:DescribeCluster',
                // Cluster-scoped by MSK; needed if a producer enables idempotence.
                'kafka-cluster:WriteDataIdempotently',
              ],
              Resource: [this.cluster.arn],
            },
            {
              Sid: 'Topics',
              Effect: 'Allow',
              Action: [
                'kafka-cluster:DescribeTopic',
                'kafka-cluster:ReadData',
                'kafka-cluster:WriteData',
              ],
              Resource: [allTopicArns],
            },
            {
              Sid: 'Groups',
              Effect: 'Allow',
              Action: [
                'kafka-cluster:DescribeGroup',
                'kafka-cluster:AlterGroup',
              ],
              Resource: [allGroupArns],
            },
          ],
        },
        tags: this.tags,
      },
      { parent: this }
    );
  }
}
