import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

/**
 * The zones the vault runs in, by zone ID: zone names differ between AWS
 * accounts, and PrivateLink needs the vault's NLB in every zone where DSS's
 * endpoint lives. `mainAccountZone` is the same zone's name in the main
 * account, where the shared VPC's subnets are chosen.
 */
export const ZONES = [
  { zoneId: 'use1-az6', mainAccountZone: 'us-east-1a' },
  { zoneId: 'use1-az1', mainAccountZone: 'us-east-1b' },
  { zoneId: 'use1-az2', mainAccountZone: 'us-east-1c' },
] as const;

/**
 * The AWS APIs the nodes call, each as a private-DNS interface endpoint, so
 * the standard hostnames resolve inside the VPC: `ecr.api` and `ecr.dkr` for
 * the image pull (layers come from S3 through the gateway endpoint), `logs`
 * for the awslogs driver, `kms` for the seal, `ec2` for attaching the node's
 * volume and for Raft `auto_join`, and `ssm`, `ssmmessages` and `ec2messages`
 * for Session Manager (no SSH), and `autoscaling` to complete the launch
 * hook. No STS: instances get their role's
 * credentials from the instance metadata service.
 */
const INTERFACE_SERVICES = [
  'ecr.api',
  'ecr.dkr',
  'logs',
  'kms',
  'ec2',
  'ssm',
  'ssmmessages',
  'ec2messages',
  'autoscaling',
] as const;
// Every endpoint admits only this account's principals, so code on a node
// can't use another account's credentials to push data out through it. Logs
// and KMS also admit only this account's resources (a key, a log group); ECR
// can't, because its token call names no resource, and SSM can't, because the
// agent reads AWS-owned documents.
const RESOURCE_SCOPED_SERVICES: ReadonlySet<string> = new Set(['logs', 'kms']);

/**
 * The vault's VPC in the OpenBao account: private subnets only, one per zone in
 * `ZONES`. The account's SCPs deny internet and NAT gateways, and none is
 * created, so the only ways out are the AWS endpoints below. DSS reaches the
 * vault through PrivateLink (see `vault.ts`).
 */
export function createNetwork(args: {
  name: string;
  region: string;
  /** `10.x` of the stack's `openbao:vpcCidr` (`topology.ts`). */
  cidrPrefix: string;
  accountId: pulumi.Input<string>;
  /** The Raft snapshot bucket, the one bucket nodes may write to. */
  snapshotBucketName: string;
  tags: Record<string, string>;
  provider: aws.Provider;
  parent: pulumi.Resource;
}) {
  const {
    name,
    region,
    cidrPrefix,
    accountId,
    snapshotBucketName,
    tags,
    provider,
    parent,
  } = args;
  const options = { provider, parent };
  const vpc = new aws.ec2.Vpc(
    name,
    {
      cidrBlock: `${cidrPrefix}.0.0/16`,
      enableDnsSupport: true,
      enableDnsHostnames: true,
      tags: { ...tags, Name: name },
    },
    options
  );
  const routeTable = new aws.ec2.RouteTable(
    `${name}-private`,
    { vpcId: vpc.id, tags: { ...tags, Name: `${name}-private` } },
    options
  );
  const subnets = ZONES.map(
    ({ zoneId }, index) =>
      new aws.ec2.Subnet(
        `${name}-private-${zoneId}`,
        {
          vpcId: vpc.id,
          availabilityZoneId: zoneId,
          cidrBlock: `${cidrPrefix}.${index}.0/24`,
          mapPublicIpOnLaunch: false,
          tags: { ...tags, Name: `${name}-private-${zoneId}` },
        },
        options
      )
  );
  // Node interfaces take fixed addresses in `.8`–`.15` of each subnet
  // (`nodeAddress` in `topology.ts`); an explicit reservation keeps AWS from
  // handing them to endpoints, the NLB or instances first.
  const nodeAddressReservations = subnets.map(
    (subnet, index) =>
      new aws.ec2.SubnetCidrReservation(
        `${name}-node-addresses-${index}`,
        {
          subnetId: subnet.id,
          cidrBlock: `${cidrPrefix}.${index}.8/29`,
          reservationType: 'explicit',
          description: 'OpenBao node addresses',
        },
        options
      )
  );
  const associations = subnets.map(
    (subnet, index) =>
      new aws.ec2.RouteTableAssociation(
        `${name}-private-${index}`,
        { subnetId: subnet.id, routeTableId: routeTable.id },
        options
      )
  );

  const endpointSecurityGroup = new aws.ec2.SecurityGroup(
    `${name}-endpoints-sg`,
    {
      name: `${name}-endpoints-sg`,
      vpcId: vpc.id,
      description: 'AWS interface endpoints: HTTPS from the OpenBao nodes',
      tags,
    },
    options
  );
  const interfaceEndpoints = INTERFACE_SERVICES.map(
    (service) =>
      new aws.ec2.VpcEndpoint(
        `${name}-${service.replace('.', '-')}`,
        {
          vpcId: vpc.id,
          serviceName: `com.amazonaws.${region}.${service}`,
          vpcEndpointType: 'Interface',
          privateDnsEnabled: true,
          subnetIds: subnets.map((subnet) => subnet.id),
          securityGroupIds: [endpointSecurityGroup.id],
          policy: pulumi.jsonStringify({
            Version: '2012-10-17',
            Statement: [
              {
                Effect: 'Allow',
                Principal: '*',
                Action: '*',
                Resource: '*',
                Condition: {
                  StringEquals: {
                    'aws:PrincipalAccount': accountId,
                    ...(RESOURCE_SCOPED_SERVICES.has(service)
                      ? { 'aws:ResourceAccount': accountId }
                      : {}),
                  },
                },
              },
            ],
          }),
          tags: { ...tags, Name: `${name}-${service}` },
        },
        { ...options, dependsOn: nodeAddressReservations }
      )
  );
  const s3 = new aws.ec2.VpcEndpoint(
    `${name}-s3`,
    {
      vpcId: vpc.id,
      serviceName: `com.amazonaws.${region}.s3`,
      vpcEndpointType: 'Gateway',
      routeTableIds: [routeTable.id],
      // Reads from two buckets only, ECR's image layers and the Amazon Linux
      // 2023 package repository (the node installs Docker from it at first
      // boot), and writes only to the vault's snapshot bucket, as this
      // account. An open policy would let a node write to any bucket.
      policy: pulumi.jsonStringify({
        Version: '2012-10-17',
        Statement: [
          {
            Effect: 'Allow',
            Principal: '*',
            Action: 's3:GetObject',
            Resource: [
              `arn:aws:s3:::prod-${region}-starport-layer-bucket/*`,
              `arn:aws:s3:::al2023-repos-${region}-de612dc2/*`,
            ],
          },
          {
            Effect: 'Allow',
            Principal: '*',
            Action: ['s3:PutObject', 's3:AbortMultipartUpload'],
            Resource: `arn:aws:s3:::${snapshotBucketName}/*`,
            Condition: { StringEquals: { 'aws:PrincipalAccount': accountId } },
          },
        ],
      }),
      tags: { ...tags, Name: `${name}-s3` },
    },
    options
  );
  // ECR layers and the AL2023 repository are in S3; node egress to S3 is this
  // prefix list.
  const s3PrefixList = aws.ec2.getPrefixListOutput(
    { name: `com.amazonaws.${region}.s3` },
    options
  );

  // The VPC resolver would answer any public name, which lets data leave as DNS
  // queries. The nodes only ever resolve AWS names, so answer only those.
  const awsDomains = new aws.route53.ResolverFirewallDomainList(
    `${name}-dns-aws`,
    {
      name: `${name}-dns-aws`,
      // Plus the instances' own `ec2.internal` hostnames, so local tools
      // resolve the node's name.
      domains: [
        'amazonaws.com.',
        '*.amazonaws.com.',
        'ec2.internal.',
        '*.ec2.internal.',
      ],
      tags,
    },
    options
  );
  const allDomains = new aws.route53.ResolverFirewallDomainList(
    `${name}-dns-all`,
    { name: `${name}-dns-all`, domains: ['*'], tags },
    options
  );
  const dnsRules = new aws.route53.ResolverFirewallRuleGroup(
    `${name}-dns`,
    { name: `${name}-dns`, tags },
    options
  );
  const dnsAllow = new aws.route53.ResolverFirewallRule(
    `${name}-dns-allow-aws`,
    {
      name: `${name}-dns-allow-aws`,
      firewallRuleGroupId: dnsRules.id,
      firewallDomainListId: awsDomains.id,
      priority: 100,
      action: 'ALLOW',
    },
    options
  );
  const dnsBlock = new aws.route53.ResolverFirewallRule(
    `${name}-dns-block-rest`,
    {
      name: `${name}-dns-block-rest`,
      firewallRuleGroupId: dnsRules.id,
      firewallDomainListId: allDomains.id,
      priority: 200,
      action: 'BLOCK',
      blockResponse: 'NXDOMAIN',
    },
    options
  );
  const dnsFirewall = new aws.route53.ResolverFirewallRuleGroupAssociation(
    `${name}-dns`,
    {
      name: `${name}-dns`,
      firewallRuleGroupId: dnsRules.id,
      vpcId: vpc.id,
      priority: 101,
      tags,
    },
    { ...options, dependsOn: [dnsAllow, dnsBlock] }
  );

  return {
    vpcId: vpc.id,
    subnetIds: subnets.map((subnet) => subnet.id),
    /** Each subnet's zone name in this account, for its EBS volumes. */
    subnetZoneNames: subnets.map((subnet) => subnet.availabilityZone),
    endpointSecurityGroupId: endpointSecurityGroup.id,
    s3PrefixListId: s3PrefixList.id,
    /** Everything that takes an address in the subnets waits for these. */
    nodeAddressReservations,
    ready: [
      ...nodeAddressReservations,
      ...associations,
      ...interfaceEndpoints,
      s3,
      dnsFirewall,
    ],
  };
}
