import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

/**
 * The two zones the stack runs in, by zone ID (names differ between
 * accounts). `zoneName` is the zone's name in this (the main) account, where
 * the PrivateLink consumer endpoint picks the shared VPC's subnets. Never
 * reorder: subnets, NAT gateways and their addresses are keyed by index.
 */
export const ZONES = [
  { zoneId: 'use1-az6', zoneName: 'us-east-1a' },
  { zoneId: 'use1-az1', zoneName: 'us-east-1b' },
] as const;

/**
 * The AWS APIs the tasks call, as private-DNS interface endpoints so that
 * traffic stays off the NAT: `ecr.api`/`ecr.dkr` for the image pull (layers
 * come from S3 through the gateway endpoint), `logs` for the migration's
 * awslogs driver and FireLens' audit output, `kms` for the vault and token
 * keys, `secretsmanager` for APP_SECRETS_JSON and the provider secrets, `sts`
 * for SDK credential calls.
 */
export const INTERFACE_SERVICES = [
  'ecr.api',
  'ecr.dkr',
  'logs',
  'kms',
  'secretsmanager',
  'sts',
] as const;
// Every endpoint admits only this account's principals; these also admit only
// this account's resources. ECR can't (its token call names no resource), STS
// neither (GetCallerIdentity).
const RESOURCE_SCOPED_SERVICES: ReadonlySet<string> = new Set([
  'logs',
  'kms',
  'secretsmanager',
]);

export type Network = {
  vpcId: pulumi.Output<string>;
  vpcCidr: string;
  /** NAT gateways and the public ALB. */
  publicSubnetIds: pulumi.Output<string>[];
  /** Tasks, the database and the NLB; egress through their zone's NAT. */
  privateSubnetIds: pulumi.Output<string>[];
  /** The NAT gateways' Elastic IPs: every outbound call leaves from these. */
  natPublicIps: pulumi.Output<string>[];
  /** Grant tasks HTTPS to it to reach the AWS APIs. */
  endpointSecurityGroupId: pulumi.Output<string>;
  /** Internet routes for the public subnets (the ALB waits for them). */
  publicReady: pulumi.Resource[];
  /** NAT routes and AWS endpoints (tasks wait for them). */
  privateReady: pulumi.Resource[];
};

/** Subnet layout of a `10.x.0.0/16`: small public /24s, roomy private /20s. */
export function subnetCidrs(cidrPrefix: string, index: number) {
  return {
    public: `${cidrPrefix}.${index}.0/24`,
    private: `${cidrPrefix}.${(index + 1) * 16}.0/20`,
  };
}

/**
 * The connector's own VPC (not the shared one): public and private subnets in
 * each zone of `ZONES`, a NAT gateway with an Elastic IP per zone (fixed egress
 * addresses), AWS interface endpoints and an S3 gateway endpoint.
 */
export function createNetwork(args: {
  name: string;
  region: string;
  cidrPrefix: string;
  accountId: pulumi.Input<string>;
  tags: Record<string, string>;
}): Network {
  const { name, region, cidrPrefix, accountId, tags } = args;
  const vpcCidr = `${cidrPrefix}.0.0/16`;
  const vpc = new aws.ec2.Vpc(name, {
    cidrBlock: vpcCidr,
    enableDnsSupport: true,
    enableDnsHostnames: true,
    tags: { ...tags, Name: name },
  });
  const internet = new aws.ec2.InternetGateway(name, {
    vpcId: vpc.id,
    tags: { ...tags, Name: name },
  });
  const publicRoutes = new aws.ec2.RouteTable(`${name}-public`, {
    vpcId: vpc.id,
    tags: { ...tags, Name: `${name}-public` },
  });
  const internetRoute = new aws.ec2.Route(`${name}-internet`, {
    routeTableId: publicRoutes.id,
    destinationCidrBlock: '0.0.0.0/0',
    gatewayId: internet.id,
  });

  const publicReady: pulumi.Resource[] = [internetRoute];
  const privateReady: pulumi.Resource[] = [];
  const publicSubnets: aws.ec2.Subnet[] = [];
  const privateSubnets: aws.ec2.Subnet[] = [];
  const privateRouteTables: aws.ec2.RouteTable[] = [];
  const natAddresses: aws.ec2.Eip[] = [];

  ZONES.forEach(({ zoneId }, index) => {
    const cidrs = subnetCidrs(cidrPrefix, index);
    const publicSubnet = new aws.ec2.Subnet(`${name}-public-${zoneId}`, {
      vpcId: vpc.id,
      availabilityZoneId: zoneId,
      cidrBlock: cidrs.public,
      mapPublicIpOnLaunch: false,
      tags: { ...tags, Name: `${name}-public-${zoneId}` },
    });
    publicSubnets.push(publicSubnet);
    const publicAssociation = new aws.ec2.RouteTableAssociation(
      `${name}-public-${zoneId}`,
      { subnetId: publicSubnet.id, routeTableId: publicRoutes.id }
    );
    publicReady.push(publicAssociation);

    // Vendors may allowlist these: never let Pulumi replace them.
    const address = new aws.ec2.Eip(
      `${name}-nat-${zoneId}`,
      { domain: 'vpc', tags: { ...tags, Name: `${name}-nat-${zoneId}` } },
      { protect: true }
    );
    natAddresses.push(address);
    const nat = new aws.ec2.NatGateway(
      `${name}-${zoneId}`,
      {
        subnetId: publicSubnet.id,
        allocationId: address.id,
        tags: { ...tags, Name: `${name}-${zoneId}` },
      },
      { dependsOn: [internetRoute, publicAssociation] }
    );

    const privateSubnet = new aws.ec2.Subnet(`${name}-private-${zoneId}`, {
      vpcId: vpc.id,
      availabilityZoneId: zoneId,
      cidrBlock: cidrs.private,
      mapPublicIpOnLaunch: false,
      tags: { ...tags, Name: `${name}-private-${zoneId}` },
    });
    privateSubnets.push(privateSubnet);
    // One route table per zone, so a zone's tasks keep egress through their
    // own NAT when the other zone is down.
    const privateRoutes = new aws.ec2.RouteTable(`${name}-private-${zoneId}`, {
      vpcId: vpc.id,
      tags: { ...tags, Name: `${name}-private-${zoneId}` },
    });
    privateRouteTables.push(privateRoutes);
    privateReady.push(
      new aws.ec2.Route(`${name}-egress-${zoneId}`, {
        routeTableId: privateRoutes.id,
        destinationCidrBlock: '0.0.0.0/0',
        natGatewayId: nat.id,
      }),
      new aws.ec2.RouteTableAssociation(`${name}-private-${zoneId}`, {
        subnetId: privateSubnet.id,
        routeTableId: privateRoutes.id,
      })
    );
  });

  const endpointSecurityGroup = new aws.ec2.SecurityGroup(
    `${name}-endpoints-sg`,
    {
      name: `${name}-endpoints-sg`,
      vpcId: vpc.id,
      description: 'AWS interface endpoints: HTTPS from the connector tasks',
      tags,
    }
  );
  for (const service of INTERFACE_SERVICES) {
    privateReady.push(
      new aws.ec2.VpcEndpoint(`${name}-${service.replace('.', '-')}`, {
        vpcId: vpc.id,
        serviceName: `com.amazonaws.${region}.${service}`,
        vpcEndpointType: 'Interface',
        privateDnsEnabled: true,
        subnetIds: privateSubnets.map((subnet) => subnet.id),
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
      })
    );
  }
  privateReady.push(
    new aws.ec2.VpcEndpoint(`${name}-s3`, {
      vpcId: vpc.id,
      serviceName: `com.amazonaws.${region}.s3`,
      vpcEndpointType: 'Gateway',
      routeTableIds: privateRouteTables.map((table) => table.id),
      // ECR's image layers, reads of any object (vendor APIs redirect file
      // downloads to presigned S3 URLs, signed by the vendor's account, and
      // this gateway route wins over the NAT for every us-east-1 bucket), and
      // this account's own buckets as this account. Only reads leave for
      // other accounts' buckets: no write can reach a bucket outside it.
      policy: pulumi.jsonStringify({
        Version: '2012-10-17',
        Statement: [
          {
            Effect: 'Allow',
            Principal: '*',
            Action: 's3:GetObject',
            Resource: '*',
          },
          {
            Effect: 'Allow',
            Principal: '*',
            Action: '*',
            Resource: '*',
            Condition: {
              StringEquals: {
                'aws:PrincipalAccount': accountId,
                'aws:ResourceAccount': accountId,
              },
            },
          },
        ],
      }),
      tags: { ...tags, Name: `${name}-s3` },
    })
  );

  return {
    vpcId: vpc.id,
    vpcCidr,
    publicSubnetIds: publicSubnets.map((subnet) => subnet.id),
    privateSubnetIds: privateSubnets.map((subnet) => subnet.id),
    natPublicIps: natAddresses.map((address) => address.publicIp),
    endpointSecurityGroupId: endpointSecurityGroup.id,
    publicReady,
    privateReady,
  };
}
