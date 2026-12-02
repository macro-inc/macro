// The vault in the OpenBao AWS account, beside the legacy one in index.ts: a
// Raft cluster of EC2 nodes, each with its own EBS volume. Every environment
// gets the same shape; `openbao:nodeCount` and the other values in
// `topology.ts` are the only differences.
//
// Everything here uses the OpenBao account's provider except the pieces DSS
// needs in the main account: the PrivateLink endpoint in the shared VPC, the
// certificate's validation record, and the CloudWatch Logs destination that
// feeds the shared Datadog Firehose.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import * as tls from '@pulumi/tls';
import { EcrImage } from '../../packages/service';
import {
  CLOUDWATCH_KINESIS_STREAM_ROLE_ARN,
  DATADOG_KINESIS_FIREHOSE_STREAM_ARN,
  stack,
} from '../../packages/shared';
import { coparse_api_vpc_filtered_subnets } from '../../packages/vpc';
import { DEPLOY_ROLE_ARN, OPENBAO_ACCOUNT_ID, openbaoAccount } from './account';
import { BASE_NAME, DURABLE, HTTPS_PORT, TAGS } from './constants';
import { createNetwork, ZONES } from './network';
import { LAUNCH_HOOK_NAME, renderNodeUserData } from './node-bootstrap';
import {
  createSnapshotStorage,
  SNAPSHOT_PREFIX,
  snapshotBucketName,
} from './snapshots';
import {
  API_PORT,
  CLUSTER_PORT,
  CLUSTER_TAG_KEY,
  NODE_TLS_SERVER_NAME,
  renderClusterServerConfig,
} from './server-config';
import {
  nodeAddress,
  parseVpcCidr,
  readTopology,
  zoneIndexForNode,
} from './topology';

/**
 * Every IAM role here lives under this path with this boundary; the deploy role
 * may create no other (the account bootstrap's `openbao-deploy-<env>`).
 */
const ROLE_PATH = `/openbao/${stack}/`;
const PERMISSIONS_BOUNDARY = `arn:aws:iam::${OPENBAO_ACCOUNT_ID}:policy/openbao-boundary-${stack}`;
/**
 * The account bootstrap's break-glass permission set. The role path has a
 * region segment unless Identity Center lives in us-east-1; in `ArnLike`, `*`
 * also matches `/`, so this covers both.
 */
const BREAK_GLASS_ROLE_PATTERN = `arn:aws:iam::${OPENBAO_ACCOUNT_ID}:role/aws-reserved/sso.amazonaws.com/*AWSReservedSSO_OpenBaoBreakGlass_*`;
/** Changes to the seal key that EventBridge reports to the alarm topic. */
const SEAL_KEY_ALARM_EVENTS = [
  'CreateGrant',
  'PutKeyPolicy',
  'ScheduleKeyDeletion',
  'DisableKey',
  'DisableKeyRotation',
];
/**
 * Amazon Linux 2023 (`al2023-ami-2023.12.20261127.0-kernel-6.1-x86_64`),
 * pinned: a new AMI only changes the launch templates, and running nodes keep
 * theirs until rolled one at a time (README "Rolling the nodes").
 */
const AMI_ID = 'ami-02771ddfb8e749b97';
/** One node's Raft data. gp3 gives 3000 IOPS at any size. */
const DATA_VOLUME_GIB = 20;
const ROOT_VOLUME_GIB = 16;
/**
 * How long a launching node may take to start OpenBao: waiting for its
 * predecessor to release the volume, installing Docker, pulling the image.
 */
const LAUNCH_TIMEOUT_SECONDS = 20 * 60;
/** A node that is down or sealed for this long raises an alarm. */
const ALARM_MINUTES = 5;

type AccountVaultArgs = {
  region: string;
  /** Only this security group may reach the vault's PrivateLink endpoint. */
  documentStorageSecurityGroupId: pulumi.Input<string>;
  sharedVpcId: string;
  /** The main account's `macro-internal.com` zone. */
  zoneId: pulumi.Input<string>;
  /**
   * Point `hostname` at the PrivateLink endpoint. Off while another vault
   * (the legacy one) still owns the record.
   */
  publishHostname: boolean;
};

/**
 * A component so its resources (the image's in particular, which awsx names
 * after its tag) don't collide with the legacy vault's in the stack.
 */
export class AccountVault extends pulumi.ComponentResource {
  public readonly outputs: ReturnType<typeof buildAccountVault>;

  constructor(name: string, args: AccountVaultArgs) {
    super('macro:openbao:AccountVault', name);
    this.outputs = buildAccountVault(this, args);
    this.registerOutputs(this.outputs);
  }
}

function buildAccountVault(parent: pulumi.Resource, args: AccountVaultArgs) {
  const {
    region,
    documentStorageSecurityGroupId,
    sharedVpcId,
    zoneId,
    publishHostname,
  } = args;
  const topology = readTopology();
  const name = `${BASE_NAME}-account`;
  /** Every node's `openbao-cluster` tag, and so what `auto_join` looks for. */
  const clusterName = `${BASE_NAME}-${stack}`;
  const tags = TAGS;
  const provider = openbaoAccount;
  // Main-account pieces use the default provider, inside this component.
  const inMain = { parent };

  const inAccount = { provider, parent };
  const mainAccountId = aws.getCallerIdentityOutput().accountId;
  const accountRootArn = `arn:aws:iam::${OPENBAO_ACCOUNT_ID}:root`;
  const arnPrefix = (service: string) =>
    `arn:aws:${service}:${region}:${OPENBAO_ACCOUNT_ID}`;

  const cidrPrefix = parseVpcCidr(topology.vpcCidr);
  const network = createNetwork({
    name: clusterName,
    region,
    cidrPrefix,
    accountId: OPENBAO_ACCOUNT_ID,
    snapshotBucketName: snapshotBucketName({
      clusterName,
      accountId: OPENBAO_ACCOUNT_ID,
      region,
    }),
    tags,
    provider,
    parent,
  });

  // --- Node role and seal key -------------------------------------------------

  // Each node's identity is fixed by its index: its zone, its Raft address,
  // and its own role, which may attach only that node's volume and interface.
  const nodePlans = Array.from({ length: topology.nodeCount }, (_, index) => {
    const nodeId = `${clusterName}-${index}`;
    const zoneIndex = zoneIndexForNode(index, ZONES.length);
    const role = new aws.iam.Role(
      `${name}-node-${index}-role`,
      {
        name: `${BASE_NAME}-node-role-${stack}-${index}`,
        path: ROLE_PATH,
        permissionsBoundary: PERMISSIONS_BOUNDARY,
        assumeRolePolicy: aws.iam.assumeRolePolicyForPrincipal({
          Service: 'ec2.amazonaws.com',
        }),
        tags,
      },
      inAccount
    );
    const instanceProfile = new aws.iam.InstanceProfile(
      `${name}-node-${index}-profile`,
      {
        name: `${BASE_NAME}-node-${stack}-${index}`,
        path: ROLE_PATH,
        role: role.name,
        tags,
      },
      inAccount
    );
    return {
      index,
      nodeId,
      zoneIndex,
      nodeIp: nodeAddress(cidrPrefix, zoneIndex, index),
      role,
      instanceProfile,
    };
  });
  // Administration only, and only by the deploy role or break-glass: no
  // data-plane actions and no grants. Key administrators can still rewrite a
  // key policy, so the seal key's policy, grant, disable and deletion events
  // raise alarms (below). The snapshot key's policy starts with it too.
  const keyAdministration = {
    sid: 'AllowKeyAdministration',
    effect: 'Allow',
    principals: [{ type: 'AWS', identifiers: [accountRootArn] }],
    conditions: [
      {
        test: 'ArnLike',
        variable: 'aws:PrincipalArn',
        values: [DEPLOY_ROLE_ARN, BREAK_GLASS_ROLE_PATTERN],
      },
    ],
    actions: [
      'kms:CancelKeyDeletion',
      'kms:CreateAlias',
      'kms:Delete*',
      'kms:Describe*',
      'kms:Disable*',
      'kms:Enable*',
      'kms:Get*',
      'kms:List*',
      'kms:Put*',
      'kms:ReplicateKey',
      'kms:Revoke*',
      'kms:ScheduleKeyDeletion',
      'kms:TagResource',
      'kms:UntagResource',
      'kms:Update*',
    ],
    resources: ['*'],
  };
  const sealKeyPolicy = aws.iam.getPolicyDocumentOutput(
    {
      statements: [
        keyAdministration,
        // The only data-plane use: the node roles, to wrap the root key.
        {
          sid: 'AllowOpenBaoSeal',
          effect: 'Allow',
          principals: [
            {
              type: 'AWS',
              identifiers: nodePlans.map(({ role }) => role.arn),
            },
          ],
          actions: ['kms:Encrypt', 'kms:Decrypt', 'kms:DescribeKey'],
          resources: ['*'],
        },
      ],
    },
    inAccount
  ).json;
  const sealAlias = `alias/${BASE_NAME}-${stack}`;
  // With a replica region, a multi-Region key: a vault restored there from a
  // snapshot unseals with the replica, which holds the same key material.
  const sealKey = new aws.kms.Key(
    `${name}-seal-key`,
    {
      description: `OpenBao auto-unseal for ${stack}`,
      deletionWindowInDays: 30,
      enableKeyRotation: true,
      multiRegion: topology.replicaRegion !== undefined,
      policy: sealKeyPolicy,
      tags,
    },
    // Losing this key makes the Raft data unrecoverable.
    { ...inAccount, ...DURABLE }
  );
  new aws.kms.Alias(
    `${name}-seal-key-alias`,
    { name: sealAlias, targetKeyId: sealKey.keyId },
    inAccount
  );
  const sealKeyReplica =
    topology.replicaRegion === undefined
      ? undefined
      : new aws.kms.ReplicaKey(
          `${name}-seal-key-replica`,
          {
            region: topology.replicaRegion,
            primaryKeyArn: sealKey.arn,
            description: `OpenBao auto-unseal for ${stack} (replica)`,
            deletionWindowInDays: 30,
            policy: sealKeyPolicy,
            tags,
          },
          { ...inAccount, ...DURABLE }
        );
  if (sealKeyReplica !== undefined) {
    new aws.kms.Alias(
      `${name}-seal-key-replica-alias`,
      {
        region: topology.replicaRegion,
        name: sealAlias,
        targetKeyId: sealKeyReplica.keyId,
      },
      inAccount
    );
  }

  const snapshots = createSnapshotStorage({
    name,
    clusterName,
    accountId: OPENBAO_ACCOUNT_ID,
    region,
    replicaRegion: topology.replicaRegion,
    retentionDays: topology.snapshotRetentionDays,
    keyAdministration,
    breakGlassRolePattern: BREAK_GLASS_ROLE_PATTERN,
    rolePath: ROLE_PATH,
    permissionsBoundary: PERMISSIONS_BOUNDARY,
    stack,
    writerRoleArns: nodePlans.map(({ role }) => role.arn),
    tags,
    provider,
    parent,
  });

  // --- Node TLS -----------------------------------------------------------------

  // TLS runs end to end: DSS to the NLB (ACM), the NLB to the node, and node to
  // node when joining. One private CA per vault, kept only in Pulumi state, and
  // one certificate every node serves. Peers verify it by name when joining;
  // the NLB doesn't verify targets. Raft traffic on the cluster port uses
  // OpenBao's own mutual TLS on top.
  const caKey = new tls.PrivateKey(
    `${name}-ca-key`,
    { algorithm: 'ECDSA', ecdsaCurve: 'P256' },
    // Replacing the CA breaks joins until every node is rolled.
    { parent, protect: true }
  );
  const caCertificate = new tls.SelfSignedCert(
    `${name}-ca`,
    {
      privateKeyPem: caKey.privateKeyPem,
      isCaCertificate: true,
      subject: { commonName: `${clusterName} node CA` },
      validityPeriodHours: 10 * 365 * 24,
      allowedUses: ['cert_signing', 'crl_signing'],
    },
    { parent, protect: true }
  );
  const nodeKey = new tls.PrivateKey(
    `${name}-node-key`,
    { algorithm: 'ECDSA', ecdsaCurve: 'P256' },
    { parent }
  );
  const nodeCertificate = new tls.LocallySignedCert(
    `${name}-node-certificate`,
    {
      certRequestPem: new tls.CertRequest(
        `${name}-node-certificate`,
        {
          privateKeyPem: nodeKey.privateKeyPem,
          subject: { commonName: NODE_TLS_SERVER_NAME },
          dnsNames: [NODE_TLS_SERVER_NAME],
        },
        { parent }
      ).certRequestPem,
      caPrivateKeyPem: caKey.privateKeyPem,
      caCertPem: caCertificate.certPem,
      validityPeriodHours: 3 * 365 * 24,
      // Reissued on the first deploy in the last 30 days; nodes pick it up when
      // rolled.
      earlyRenewalHours: 30 * 24,
      allowedUses: ['digital_signature', 'server_auth', 'client_auth'],
    },
    { parent }
  );
  // Not in user data, which anyone who can describe the instance may read.
  const nodeKeyParameter = new aws.ssm.Parameter(
    `${name}-node-key`,
    {
      name: `/openbao/${stack}/node-tls-key`,
      type: 'SecureString',
      value: nodeKey.privateKeyPem,
      tags,
    },
    inAccount
  );

  // --- Security groups ----------------------------------------------------------

  const loadBalancerSecurityGroup = new aws.ec2.SecurityGroup(
    `${name}-nlb-sg`,
    {
      name: `${BASE_NAME}-nlb-sg-${stack}`,
      vpcId: network.vpcId,
      description: 'OpenBao NLB: PrivateLink from DSS, HTTPS from the nodes',
      tags,
    },
    inAccount
  );
  const nodeSecurityGroup = new aws.ec2.SecurityGroup(
    `${name}-node-sg`,
    {
      name: `${BASE_NAME}-node-sg-${stack}`,
      vpcId: network.vpcId,
      description: 'OpenBao nodes: API from the NLB, API and Raft from peers',
      tags,
    },
    inAccount
  );
  // In the main account's shared VPC: the PrivateLink endpoint DSS calls.
  const consumerEndpointSecurityGroup = new aws.ec2.SecurityGroup(
    `${name}-consumer-sg`,
    {
      name: `${BASE_NAME}-consumer-sg-${stack}`,
      vpcId: sharedVpcId,
      description: 'OpenBao PrivateLink endpoint: HTTPS from DSS only',
      tags,
    },
    inMain
  );

  new aws.vpc.SecurityGroupIngressRule(
    `${name}-consumer-in-dss`,
    {
      securityGroupId: consumerEndpointSecurityGroup.id,
      description: 'HTTPS from the document storage service',
      referencedSecurityGroupId: documentStorageSecurityGroupId,
      ipProtocol: 'tcp',
      fromPort: HTTPS_PORT,
      toPort: HTTPS_PORT,
      tags,
    },
    inMain
  );
  // PrivateLink traffic arrives from the NLB's own addresses, so the consumer
  // endpoint's security group above is what admits DSS (the NLB skips its
  // inbound rules for PrivateLink traffic). This rule is the operator tunnel: an
  // SSM port-forward runs on a node and reaches the NLB from there.
  new aws.vpc.SecurityGroupIngressRule(
    `${name}-nlb-in-node`,
    {
      securityGroupId: loadBalancerSecurityGroup.id,
      description: 'HTTPS from the OpenBao nodes (operator SSM tunnel)',
      referencedSecurityGroupId: nodeSecurityGroup.id,
      ipProtocol: 'tcp',
      fromPort: HTTPS_PORT,
      toPort: HTTPS_PORT,
      tags,
    },
    inAccount
  );
  new aws.vpc.SecurityGroupEgressRule(
    `${name}-nlb-out-node`,
    {
      securityGroupId: loadBalancerSecurityGroup.id,
      description: 'OpenBao API and health checks',
      referencedSecurityGroupId: nodeSecurityGroup.id,
      ipProtocol: 'tcp',
      fromPort: API_PORT,
      toPort: API_PORT,
      tags,
    },
    inAccount
  );
  const nodeRules = [
    new aws.vpc.SecurityGroupIngressRule(
      `${name}-node-in-nlb`,
      {
        securityGroupId: nodeSecurityGroup.id,
        description: 'OpenBao API from the NLB',
        referencedSecurityGroupId: loadBalancerSecurityGroup.id,
        ipProtocol: 'tcp',
        fromPort: API_PORT,
        toPort: API_PORT,
        tags,
      },
      inAccount
    ),
    // Joining goes to a peer's API port; Raft and request forwarding to its
    // cluster port.
    ...[API_PORT, CLUSTER_PORT].flatMap((port) => [
      new aws.vpc.SecurityGroupIngressRule(
        `${name}-node-in-peers-${port}`,
        {
          securityGroupId: nodeSecurityGroup.id,
          description: `Port ${port} from peer nodes`,
          referencedSecurityGroupId: nodeSecurityGroup.id,
          ipProtocol: 'tcp',
          fromPort: port,
          toPort: port,
          tags,
        },
        inAccount
      ),
      new aws.vpc.SecurityGroupEgressRule(
        `${name}-node-out-peers-${port}`,
        {
          securityGroupId: nodeSecurityGroup.id,
          description: `Port ${port} to peer nodes`,
          referencedSecurityGroupId: nodeSecurityGroup.id,
          ipProtocol: 'tcp',
          fromPort: port,
          toPort: port,
          tags,
        },
        inAccount
      ),
    ]),
    // No 0.0.0.0/0: a node reaches only its peers, the AWS endpoints, S3 (image
    // layers and packages), and its own NLB (the operator tunnel).
    new aws.vpc.SecurityGroupEgressRule(
      `${name}-node-endpoints-out`,
      {
        securityGroupId: nodeSecurityGroup.id,
        description: 'HTTPS to the AWS interface endpoints',
        referencedSecurityGroupId: network.endpointSecurityGroupId,
        ipProtocol: 'tcp',
        fromPort: HTTPS_PORT,
        toPort: HTTPS_PORT,
        tags,
      },
      inAccount
    ),
    new aws.vpc.SecurityGroupEgressRule(
      `${name}-node-s3-out`,
      {
        securityGroupId: nodeSecurityGroup.id,
        description:
          'HTTPS to S3 through the gateway endpoint (image layers, packages)',
        prefixListId: network.s3PrefixListId,
        ipProtocol: 'tcp',
        fromPort: HTTPS_PORT,
        toPort: HTTPS_PORT,
        tags,
      },
      inAccount
    ),
    new aws.vpc.SecurityGroupEgressRule(
      `${name}-node-nlb-out`,
      {
        securityGroupId: nodeSecurityGroup.id,
        description: 'HTTPS to its own NLB (operator SSM tunnel)',
        referencedSecurityGroupId: loadBalancerSecurityGroup.id,
        ipProtocol: 'tcp',
        fromPort: HTTPS_PORT,
        toPort: HTTPS_PORT,
        tags,
      },
      inAccount
    ),
    new aws.vpc.SecurityGroupIngressRule(
      `${name}-endpoints-in-node`,
      {
        securityGroupId: network.endpointSecurityGroupId,
        description: 'HTTPS from the OpenBao nodes',
        referencedSecurityGroupId: nodeSecurityGroup.id,
        ipProtocol: 'tcp',
        fromPort: HTTPS_PORT,
        toPort: HTTPS_PORT,
        tags,
      },
      inAccount
    ),
  ];

  // --- TLS, the NLB, and PrivateLink ------------------------------------------

  // Issued in the OpenBao account for the vault's name, validated through the
  // main account's zone.
  const certificate = new aws.acm.Certificate(
    `${name}-certificate`,
    { domainName: topology.hostname, validationMethod: 'DNS', tags },
    inAccount
  );
  const validation = certificate.domainValidationOptions[0];
  const validationRecord = new aws.route53.Record(
    `${name}-certificate-validation`,
    {
      zoneId,
      name: validation.resourceRecordName,
      type: validation.resourceRecordType,
      records: [validation.resourceRecordValue],
      ttl: 300,
    },
    inMain
  );
  const validatedCertificate = new aws.acm.CertificateValidation(
    `${name}-certificate`,
    {
      certificateArn: certificate.arn,
      validationRecordFqdns: [validationRecord.fqdn],
    },
    inAccount
  );

  // Internal, in the vault's VPC; PrivateLink exposes it to the shared VPC.
  const loadBalancer = new aws.lb.LoadBalancer(
    `${name}-nlb`,
    {
      name: `${BASE_NAME}-${stack}`,
      internal: true,
      loadBalancerType: 'network',
      subnets: network.subnetIds,
      securityGroups: [loadBalancerSecurityGroup.id],
      enforceSecurityGroupInboundRulesOnPrivateLinkTraffic: 'off',
      enableCrossZoneLoadBalancing: true,
      tags,
    },
    { ...inAccount, dependsOn: network.nodeAddressReservations }
  );
  const targetGroup = new aws.lb.TargetGroup(
    `${name}-nlb-tg`,
    {
      name: `${BASE_NAME}-${stack}`,
      vpcId: network.vpcId,
      targetType: 'instance',
      protocol: 'TLS',
      port: API_PORT,
      preserveClientIp: 'false',
      deregistrationDelay: 15,
      healthCheck: {
        protocol: 'HTTPS',
        // Active and standby answer 200 (standbys forward to the active node).
        // Sealed (503) and not yet initialized or joined (501) stay out of
        // rotation; before init every node is out, and the NLB fails open.
        path: '/v1/sys/health?standbyok=true',
        matcher: '200',
        interval: 10,
        timeout: 5,
        healthyThreshold: 2,
        unhealthyThreshold: 2,
      },
      tags,
    },
    inAccount
  );
  const listener = new aws.lb.Listener(
    `${name}-tls`,
    {
      loadBalancerArn: loadBalancer.arn,
      port: HTTPS_PORT,
      protocol: 'TLS',
      sslPolicy: 'ELBSecurityPolicy-TLS13-1-2-2021-06',
      certificateArn: validatedCertificate.certificateArn,
      defaultActions: [{ type: 'forward', targetGroupArn: targetGroup.arn }],
      tags,
    },
    inAccount
  );

  // Only the main account may connect, and every connection needs acceptance;
  // the one accepted below is DSS's endpoint in the shared VPC.
  const endpointService = new aws.ec2.VpcEndpointService(
    `${name}-service`,
    {
      acceptanceRequired: true,
      networkLoadBalancerArns: [loadBalancer.arn],
      allowedPrincipals: [
        pulumi.interpolate`arn:aws:iam::${mainAccountId}:root`,
      ],
      tags: { ...tags, Name: clusterName },
    },
    inAccount
  );
  const consumerEndpoint = new aws.ec2.VpcEndpoint(
    `${name}-consumer`,
    {
      vpcId: sharedVpcId,
      serviceName: endpointService.serviceName,
      vpcEndpointType: 'Interface',
      privateDnsEnabled: false,
      subnetIds: coparse_api_vpc_filtered_subnets(
        ZONES.map((zone) => zone.mainAccountZone)
      ),
      securityGroupIds: [consumerEndpointSecurityGroup.id],
      tags: { ...tags, Name: clusterName },
    },
    inMain
  );
  new aws.ec2.VpcEndpointConnectionAccepter(
    `${name}-consumer`,
    {
      vpcEndpointServiceId: endpointService.id,
      vpcEndpointId: consumerEndpoint.id,
    },
    inAccount
  );
  if (publishHostname) {
    new aws.route53.Record(
      `${name}-dns`,
      {
        zoneId,
        name: topology.hostname,
        type: 'A',
        aliases: [
          {
            name: consumerEndpoint.dnsEntries[0].dnsName,
            zoneId: consumerEndpoint.dnsEntries[0].hostedZoneId,
            evaluateTargetHealth: false,
          },
        ],
      },
      inMain
    );
  }

  // --- Image and logs -----------------------------------------------------------

  // The same image as the legacy vault, pushed to this account's ECR so the
  // pull stays inside it. Nodes run it by digest.
  const image = new EcrImage(
    `${name}-ecr-image`,
    {
      repositoryId: `${name}-ecr-${stack}`,
      repositoryName: clusterName,
      imageId: `${name}-image-${stack}`,
      imagePath: `${__dirname}/image`,
      dockerfile: 'Dockerfile',
      platform: { family: 'linux', architecture: 'amd64' },
      // Nodes pull this image on every start; never delete it with images.
      forceDelete: false,
      tags,
    },
    { parent, providers: { aws: provider } }
  );

  // One Datadog path: the log group here subscribes to a Logs destination in
  // the main account, which writes into the same shared Firehose. Datadog names
  // a non-Lambda group's service after it: `service:openbao-<env>`.
  const logGroup = new aws.cloudwatch.LogGroup(
    `${name}-logs`,
    { name: clusterName, retentionInDays: 30, tags },
    inAccount
  );
  const logDestination = new aws.cloudwatch.LogDestination(
    `${name}-logs-destination`,
    {
      name: clusterName,
      targetArn: DATADOG_KINESIS_FIREHOSE_STREAM_ARN,
      roleArn: CLOUDWATCH_KINESIS_STREAM_ROLE_ARN,
      tags,
    },
    inMain
  );
  const logDestinationPolicy = new aws.cloudwatch.LogDestinationPolicy(
    `${name}-logs-destination`,
    {
      destinationName: logDestination.name,
      accessPolicy: pulumi.jsonStringify({
        Version: '2012-10-17',
        Statement: [
          {
            Effect: 'Allow',
            Principal: { AWS: OPENBAO_ACCOUNT_ID },
            Action: 'logs:PutSubscriptionFilter',
            Resource: logDestination.arn,
          },
        ],
      }),
    },
    inMain
  );
  new aws.cloudwatch.LogSubscriptionFilter(
    `${name}-logs-datadog`,
    {
      name: `${BASE_NAME}-datadog-${stack}`,
      logGroup: logGroup.name,
      destinationArn: logDestination.arn,
      filterPattern: '',
    },
    { ...inAccount, dependsOn: [logDestinationPolicy] }
  );

  // --- Nodes --------------------------------------------------------------------

  // Each node is its own one-instance Auto Scaling group pinned to one zone,
  // with a volume and a network interface that outlive its instances. The
  // group replaces a failed instance; the replacement attaches both and comes
  // back with the same Raft identity and address (Raft knows peers by
  // address). Pulumi never replaces a running instance: a changed launch
  // template applies when a node is rolled (README "Rolling the nodes").
  const nodes = nodePlans.map((plan) => {
    const { index, nodeId, zoneIndex } = plan;
    const nodeTags = {
      ...tags,
      Name: nodeId,
      [CLUSTER_TAG_KEY]: clusterName,
      'openbao:node': nodeId,
      // Launch-template tags don't get the provider's default tags.
      'openbao:env': stack,
    };
    const volume = new aws.ebs.Volume(
      `${name}-data-${index}`,
      {
        availabilityZone: network.subnetZoneNames[zoneIndex],
        size: DATA_VOLUME_GIB,
        type: 'gp3',
        encrypted: true,
        tags: nodeTags,
      },
      // The node's Raft data; losing every volume loses the vault.
      { ...inAccount, ...DURABLE }
    );
    // A pinned address: even if the interface is ever re-created, the node
    // keeps its Raft address.
    const networkInterface = new aws.ec2.NetworkInterface(
      `${name}-node-${index}-address`,
      {
        subnetId: network.subnetIds[zoneIndex],
        privateIp: plan.nodeIp,
        securityGroups: [nodeSecurityGroup.id],
        description: `OpenBao node ${nodeId}: its stable Raft address`,
        tags: nodeTags,
      },
      {
        ...inAccount,
        ...DURABLE,
        dependsOn: network.nodeAddressReservations,
      }
    );
    return { ...plan, nodeTags, volume, networkInterface };
  });

  const nodePolicies = nodes.map(
    ({ index, nodeId, role, volume, networkInterface }) =>
      new aws.iam.RolePolicy(
        `${name}-node-${index}`,
        {
          role: role.id,
          policy: pulumi.jsonStringify({
            Version: '2012-10-17',
            Statement: [
              {
                Sid: 'SessionManager',
                Effect: 'Allow',
                Action: [
                  'ssm:UpdateInstanceInformation',
                  'ssmmessages:CreateControlChannel',
                  'ssmmessages:CreateDataChannel',
                  'ssmmessages:OpenControlChannel',
                  'ssmmessages:OpenDataChannel',
                  'ec2messages:AcknowledgeMessage',
                  'ec2messages:DeleteMessage',
                  'ec2messages:FailMessage',
                  'ec2messages:GetEndpoint',
                  'ec2messages:GetMessages',
                  'ec2messages:SendReply',
                ],
                Resource: '*',
              },
              {
                // Raft auto_join lists the tagged instances. Describe calls don't
                // support resource-level permissions.
                Sid: 'DiscoverPeers',
                Effect: 'Allow',
                Action: 'ec2:DescribeInstances',
                Resource: '*',
              },
              {
                // Only this node's volume and interface, and only to an instance
                // of this node.
                Sid: 'AttachOwnVolumeAndInterface',
                Effect: 'Allow',
                Action: ['ec2:AttachVolume', 'ec2:AttachNetworkInterface'],
                Resource: [
                  volume.arn,
                  pulumi.interpolate`${arnPrefix('ec2')}:network-interface/${networkInterface.id}`,
                ],
              },
              {
                Sid: 'CompleteOwnLaunch',
                Effect: 'Allow',
                Action: 'autoscaling:CompleteLifecycleAction',
                Resource: `${arnPrefix('autoscaling')}:autoScalingGroup:*:autoScalingGroupName/${nodeId}`,
              },
              {
                Sid: 'AttachToOwnInstance',
                Effect: 'Allow',
                Action: ['ec2:AttachVolume', 'ec2:AttachNetworkInterface'],
                Resource: `${arnPrefix('ec2')}:instance/*`,
                Condition: {
                  StringEquals: { 'aws:ResourceTag/openbao:node': nodeId },
                },
              },
              {
                // The data volumes use the account's EBS key.
                Sid: 'EncryptedVolumes',
                Effect: 'Allow',
                Action: 'kms:CreateGrant',
                Resource: '*',
                Condition: {
                  StringEquals: {
                    'kms:ViaService': `ec2.${region}.amazonaws.com`,
                  },
                  Bool: { 'kms:GrantIsForAWSResource': 'true' },
                },
              },
              {
                Sid: 'ReadTlsKey',
                Effect: 'Allow',
                Action: 'ssm:GetParameter',
                Resource: nodeKeyParameter.arn,
              },
              {
                Sid: 'DecryptTlsKey',
                Effect: 'Allow',
                Action: 'kms:Decrypt',
                Resource: '*',
                Condition: {
                  StringEquals: {
                    'kms:ViaService': `ssm.${region}.amazonaws.com`,
                  },
                },
              },
              {
                Sid: 'PullImage',
                Effect: 'Allow',
                Action: [
                  'ecr:BatchCheckLayerAvailability',
                  'ecr:BatchGetImage',
                  'ecr:GetDownloadUrlForLayer',
                ],
                Resource: image.ecr.repository.arn,
              },
              {
                Sid: 'EcrLogin',
                Effect: 'Allow',
                Action: 'ecr:GetAuthorizationToken',
                Resource: '*',
              },
              {
                Sid: 'WriteLogs',
                Effect: 'Allow',
                Action: ['logs:CreateLogStream', 'logs:PutLogEvents'],
                Resource: pulumi.interpolate`${logGroup.arn}:*`,
              },
              {
                // Write only: a node can't list, read or delete a snapshot.
                Sid: 'WriteSnapshots',
                Effect: 'Allow',
                Action: ['s3:PutObject', 's3:AbortMultipartUpload'],
                Resource: pulumi.interpolate`${snapshots.bucketArn}/${SNAPSHOT_PREFIX}*`,
              },
            ],
          }),
        },
        inAccount
      )
  );

  const autoScalingGroups = nodes.map(
    ({
      index,
      nodeId,
      zoneIndex,
      nodeIp,
      instanceProfile,
      nodeTags,
      volume,
      networkInterface,
    }) => {
      const userData = pulumi
        .all([
          sealKey.arn,
          volume.id,
          networkInterface.id,
          image.image.imageUri,
          caCertificate.certPem,
          nodeCertificate.certPem,
          nodeKeyParameter.name,
          snapshots.bucketName,
        ])
        .apply(
          ([
            sealKeyArn,
            volumeId,
            networkInterfaceId,
            imageUri,
            caPem,
            nodePem,
            keyName,
            snapshotBucket,
          ]) =>
            Buffer.from(
              renderNodeUserData({
                region,
                nodeId,
                volumeId,
                networkInterfaceId,
                nodeIp,
                imageUri,
                logGroupName: clusterName,
                serverConfig: renderClusterServerConfig({
                  nodeId,
                  region,
                  sealKeyArn,
                  clusterTag: clusterName,
                }),
                caCertificatePem: caPem,
                nodeCertificatePem: nodePem,
                tlsKeyParameterName: keyName,
                snapshotBucket,
                snapshotPrefix: SNAPSHOT_PREFIX,
              })
            ).toString('base64')
        );
      const launchTemplate = new aws.ec2.LaunchTemplate(
        `${name}-node-${index}`,
        {
          name: nodeId,
          imageId: AMI_ID,
          instanceType: topology.instanceType,
          iamInstanceProfile: { arn: instanceProfile.arn },
          vpcSecurityGroupIds: [nodeSecurityGroup.id],
          userData,
          // IMDSv2 only, one hop: the container shares the host's network.
          metadataOptions: {
            httpEndpoint: 'enabled',
            httpTokens: 'required',
            httpPutResponseHopLimit: 1,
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
            { resourceType: 'instance', tags: nodeTags },
            { resourceType: 'volume', tags: nodeTags },
            { resourceType: 'network-interface', tags: nodeTags },
          ],
          updateDefaultVersion: true,
          tags,
        },
        inAccount
      );
      return new aws.autoscaling.Group(
        `${name}-node-${index}`,
        {
          name: nodeId,
          minSize: 1,
          maxSize: 1,
          desiredCapacity: 1,
          vpcZoneIdentifiers: [network.subnetIds[zoneIndex]],
          launchTemplate: {
            id: launchTemplate.id,
            version: launchTemplate.latestVersion.apply(String),
          },
          targetGroupArns: [targetGroup.arn],
          // EC2 status only: a sealed node needs an operator, not a new
          // instance, so load balancer health never terminates one.
          healthCheckType: 'EC2',
          healthCheckGracePeriod: 300,
          // Longer than the launch hook, which holds a new instance out of
          // service until OpenBao answers.
          waitForCapacityTimeout: `${LAUNCH_TIMEOUT_SECONDS / 60 + 5}m`,
          enabledMetrics: ['GroupInServiceInstances'],
          // A launching instance stays out of service until its OpenBao
          // answers (`openbao-started`); one that never does is abandoned
          // and replaced. Initial hooks also cover the group's first launch.
          initialLifecycleHooks: [
            {
              name: LAUNCH_HOOK_NAME,
              lifecycleTransition: 'autoscaling:EC2_INSTANCE_LAUNCHING',
              defaultResult: 'ABANDON',
              heartbeatTimeout: LAUNCH_TIMEOUT_SECONDS,
            },
          ],
          // The provider's default tags don't reach Auto Scaling groups.
          tags: [
            { key: 'Name', value: nodeId, propagateAtLaunch: false },
            { key: 'openbao:env', value: stack, propagateAtLaunch: false },
          ],
        },
        {
          ...inAccount,
          dependsOn: [
            listener,
            nodePolicies[index],
            ...nodeRules,
            ...network.ready,
          ],
        }
      );
    }
  );

  // --- Backup -------------------------------------------------------------------

  // Daily EBS snapshots of every node's volume. Each is crash-consistent, and
  // Raft's store is crash-safe, so any one restores a node (README "Restore").
  const backupVault = new aws.backup.Vault(
    `${name}-backup`,
    { name: clusterName, tags },
    { ...inAccount, ...DURABLE }
  );
  const backupPlan = new aws.backup.Plan(
    `${name}-backup`,
    {
      name: clusterName,
      rules: [
        {
          ruleName: 'daily',
          targetVaultName: backupVault.name,
          schedule: 'cron(0 5 * * ? *)',
          lifecycle: { deleteAfter: 14 },
        },
      ],
      tags,
    },
    inAccount
  );
  const backupRole = new aws.iam.Role(
    `${name}-backup-role`,
    {
      name: `${BASE_NAME}-backup-role-${stack}`,
      path: ROLE_PATH,
      permissionsBoundary: PERMISSIONS_BOUNDARY,
      assumeRolePolicy: aws.iam.assumeRolePolicyForPrincipal({
        Service: 'backup.amazonaws.com',
      }),
      managedPolicyArns: [
        'arn:aws:iam::aws:policy/service-role/AWSBackupServiceRolePolicyForBackup',
        'arn:aws:iam::aws:policy/service-role/AWSBackupServiceRolePolicyForRestores',
      ],
      tags,
    },
    inAccount
  );
  new aws.backup.Selection(
    `${name}-backup`,
    {
      name: `${BASE_NAME}-data-${stack}`,
      planId: backupPlan.id,
      iamRoleArn: backupRole.arn,
      resources: nodes.map(({ volume }) => volume.arn),
    },
    inAccount
  );

  // --- Alarms -------------------------------------------------------------------

  // CloudWatch alarms notify only topics in their own account. Subscribing this
  // topic to on-call is a follow-up (README "Moving the vault to the OpenBao
  // account").
  const alarmTopic = new aws.sns.Topic(
    `${name}-alarms`,
    { name: `${BASE_NAME}-alarms-${stack}`, tags },
    inAccount
  );
  // Replaces the default policy: CloudWatch alarms and EventBridge rules in
  // this account may publish.
  const alarmTopicPolicy = new aws.sns.TopicPolicy(
    `${name}-alarms`,
    {
      arn: alarmTopic.arn,
      policy: pulumi.jsonStringify({
        Version: '2012-10-17',
        Statement: [
          {
            Sid: 'AlarmsAndEventsPublish',
            Effect: 'Allow',
            Principal: {
              Service: ['cloudwatch.amazonaws.com', 'events.amazonaws.com'],
            },
            Action: 'sns:Publish',
            Resource: alarmTopic.arn,
            Condition: {
              StringEquals: { 'aws:SourceAccount': OPENBAO_ACCOUNT_ID },
            },
          },
        ],
      }),
    },
    inAccount
  );
  // EventBridge sees the account's CloudTrail management events (the org
  // trail) and AWS Backup's job events.
  const eventAlarms = {
    'seal-key-change': {
      description:
        'The OpenBao seal key got a grant, a new policy, was disabled, or was scheduled for deletion.',
      eventPattern: pulumi.jsonStringify({
        source: ['aws.kms'],
        'detail-type': ['AWS API Call via CloudTrail'],
        detail: {
          eventSource: ['kms.amazonaws.com'],
          eventName: SEAL_KEY_ALARM_EVENTS,
          resources: { ARN: [sealKey.arn] },
        },
      }),
    },
    'backup-failed': {
      description: 'An OpenBao volume backup failed, was aborted or expired.',
      eventPattern: pulumi.jsonStringify({
        source: ['aws.backup'],
        'detail-type': ['Backup Job State Change'],
        detail: {
          state: ['FAILED', 'ABORTED', 'EXPIRED'],
          backupVaultName: [backupVault.name],
        },
      }),
    },
  };
  for (const [alarm, { description, eventPattern }] of Object.entries(
    eventAlarms
  )) {
    const rule = new aws.cloudwatch.EventRule(
      `${name}-${alarm}`,
      {
        name: `${clusterName}-${alarm}`,
        description,
        eventPattern,
        tags,
      },
      inAccount
    );
    new aws.cloudwatch.EventTarget(
      `${name}-${alarm}`,
      { rule: rule.name, arn: alarmTopic.arn },
      { ...inAccount, dependsOn: [alarmTopicPolicy] }
    );
  }
  new aws.cloudwatch.MetricAlarm(
    `${name}-unhealthy-alarm`,
    {
      name: `${BASE_NAME}-unhealthy-${stack}`,
      namespace: 'AWS/NetworkELB',
      metricName: 'HealthyHostCount',
      statistic: 'Minimum',
      period: 60,
      evaluationPeriods: ALARM_MINUTES,
      threshold: topology.nodeCount,
      comparisonOperator: 'LessThanThreshold',
      treatMissingData: 'breaching',
      dimensions: {
        LoadBalancer: loadBalancer.arnSuffix,
        TargetGroup: targetGroup.arnSuffix,
      },
      alarmDescription:
        'An OpenBao node is down, sealed, or not joined (healthy means active or standby).',
      alarmActions: [alarmTopic.arn],
      okActions: [alarmTopic.arn],
      tags,
    },
    inAccount
  );
  autoScalingGroups.forEach((group, index) => {
    new aws.cloudwatch.MetricAlarm(
      `${name}-node-${index}-down-alarm`,
      {
        name: `${nodes[index].nodeId}-no-instance`,
        namespace: 'AWS/AutoScaling',
        metricName: 'GroupInServiceInstances',
        statistic: 'Minimum',
        period: 60,
        evaluationPeriods: ALARM_MINUTES,
        threshold: 1,
        comparisonOperator: 'LessThanThreshold',
        treatMissingData: 'breaching',
        dimensions: { AutoScalingGroupName: group.name },
        alarmDescription: `OpenBao node ${nodes[index].nodeId} has no instance in service: none launched, or none started OpenBao within the launch hook's timeout.`,
        alarmActions: [alarmTopic.arn],
        okActions: [alarmTopic.arn],
        tags,
      },
      inAccount
    );
  });

  return {
    accountId: OPENBAO_ACCOUNT_ID,
    clusterName,
    nodes: nodes.map(({ nodeId, zoneIndex, volume }, index) => ({
      nodeId,
      zoneId: ZONES[zoneIndex].zoneId,
      volumeId: volume.id,
      autoScalingGroupName: autoScalingGroups[index].name,
    })),
    sealKeyArn: sealKey.arn,
    /** The seal key's replica in `replicaRegion`, which a restore there unseals with. */
    sealKeyReplicaArn: sealKeyReplica?.arn,
    snapshotBucketName: snapshots.bucketName,
    snapshotKeyArn: snapshots.keyArn,
    /** Operators verify node TLS against this (not a secret). */
    nodeCaCertificatePem: caCertificate.certPem,
    backupRoleArn: backupRole.arn,
    backupVaultName: backupVault.name,
    /** The operator tunnel's remote host, reached from a node. */
    loadBalancerDnsName: loadBalancer.dnsName,
    /** What the follow-up points the vault's hostname at. */
    consumerEndpointDnsName: consumerEndpoint.dnsEntries[0].dnsName,
    consumerEndpointZoneId: consumerEndpoint.dnsEntries[0].hostedZoneId,
  };
}
