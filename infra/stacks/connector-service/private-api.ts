import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import { coparse_api_vpc_filtered_subnets } from '../../packages/vpc';
import { PRIVATE_PORT, TLS_PORT } from './constants';
import { type Network, ZONES } from './network';

export type PrivateApi = {
  targetGroup: aws.lb.TargetGroup;
  loadBalancer: aws.lb.LoadBalancer;
  /** The NLB's group; the task group admits it on PRIVATE_PORT. */
  securityGroup: aws.ec2.SecurityGroup;
  endpointServiceName: pulumi.Output<string>;
  /** The consumer endpoint's regional DNS name (a dev tunnel forwards to it). */
  endpointDnsName: pulumi.Output<string>;
  /** The target group is attached to the NLB once these exist. */
  ready: pulumi.Resource[];
};

/**
 * The private API, reachable only from Macro's shared VPC through PrivateLink:
 * an internal NLB in the connector VPC terminates TLS for `hostname` and
 * forwards to the tasks' PRIVATE_PORT; a VPC endpoint service exposes it, and
 * its one consumer is an interface endpoint in the shared VPC whose security
 * group admits only `consumerSecurityGroupIds`. PrivateLink is one-way: Macro
 * can call the connector, the connector can't reach into Macro.
 */
export function createPrivateApi(args: {
  name: string;
  network: Network;
  hostname: string;
  /**
   * The one principal allowed to connect an endpoint to the service: the
   * identity CI deploys as, which creates the consumer endpoint below.
   */
  connectionPrincipalArn: pulumi.Input<string>;
  /** The shared VPC, where the consumer endpoint lives. */
  sharedVpcId: pulumi.Input<string>;
  /** The callers' groups (agent_harness_service, document_storage_service). */
  consumerSecurityGroupIds: { name: string; id: pulumi.Input<string> }[];
  /** The public `macro-internal.com` zone (certificate and alias record). */
  zoneId: pulumi.Input<string>;
  /**
   * Dev only: an SSM box in the shared VPC whose port-forward reaches the
   * consumer endpoint (`groupId`, admitted on TLS_PORT), and a name in the
   * zone on the certificate that resolves to 127.0.0.1 (`hostname`), so a
   * local client at the forward's end verifies TLS.
   */
  tunnel?: { groupId?: pulumi.Input<string>; hostname?: string };
  tags: Record<string, string>;
}): PrivateApi {
  const {
    name,
    network,
    hostname,
    connectionPrincipalArn,
    sharedVpcId,
    consumerSecurityGroupIds,
    zoneId,
    tunnel,
    tags,
  } = args;
  const tunnelHostname = tunnel?.hostname;

  const certificate = new aws.acm.Certificate(`${name}-private`, {
    domainName: hostname,
    subjectAlternativeNames: tunnelHostname ? [tunnelHostname] : [],
    validationMethod: 'DNS',
    tags,
  });
  const validationRecord = (resourceName: string, host: string) => {
    const option = certificate.domainValidationOptions.apply((options) => {
      const match = options.find((o) => o.domainName === host);
      if (!match) {
        throw new Error(`no ACM validation option for ${host}`);
      }
      return match;
    });
    return new aws.route53.Record(resourceName, {
      zoneId,
      name: option.resourceRecordName,
      type: option.resourceRecordType,
      records: [option.resourceRecordValue],
      ttl: 300,
    });
  };
  const validationRecords = [
    validationRecord(`${name}-private-validation`, hostname),
    ...(tunnelHostname
      ? [validationRecord(`${name}-tunnel-validation`, tunnelHostname)]
      : []),
  ];
  const validatedCertificate = new aws.acm.CertificateValidation(
    `${name}-private`,
    {
      certificateArn: certificate.arn,
      validationRecordFqdns: validationRecords.map((record) => record.fqdn),
    }
  );

  const securityGroup = new aws.ec2.SecurityGroup(`${name}-nlb-sg`, {
    name: `${name}-nlb-sg`,
    vpcId: network.vpcId,
    description: 'Connector private NLB: PrivateLink in, the tasks out',
    tags,
  });
  const loadBalancer = new aws.lb.LoadBalancer(`${name}-nlb`, {
    name: `${name}-nlb`,
    internal: true,
    loadBalancerType: 'network',
    subnets: network.privateSubnetIds,
    securityGroups: [securityGroup.id],
    // PrivateLink traffic arrives from the NLB's own addresses: the consumer
    // endpoint's group below is the control, not this one's inbound rules.
    enforceSecurityGroupInboundRulesOnPrivateLinkTraffic: 'off',
    enableCrossZoneLoadBalancing: true,
    tags,
  });
  const targetGroup = new aws.lb.TargetGroup(`${name}-private`, {
    name: `${name}-private`,
    vpcId: network.vpcId,
    targetType: 'ip',
    protocol: 'TCP',
    port: PRIVATE_PORT,
    preserveClientIp: 'false',
    deregistrationDelay: 30,
    healthCheck: {
      protocol: 'HTTP',
      path: '/health',
      matcher: '200',
      interval: 10,
      timeout: 5,
      healthyThreshold: 2,
      unhealthyThreshold: 2,
    },
    tags,
  });
  const listener = new aws.lb.Listener(`${name}-private-tls`, {
    loadBalancerArn: loadBalancer.arn,
    port: TLS_PORT,
    protocol: 'TLS',
    sslPolicy: 'ELBSecurityPolicy-TLS13-1-2-2021-06',
    certificateArn: validatedCertificate.certificateArn,
    defaultActions: [{ type: 'forward', targetGroupArn: targetGroup.arn }],
    tags,
  });

  // Only the deploy principal may connect an endpoint, and its connections
  // are accepted as they come: an accepter raced the endpoint's provisioning
  // (AWS refused the accept as "still provisioning" and the provider never
  // retried). Not the account root: dev and prod share the account, and the
  // NLB skips its inbound rules for PrivateLink traffic, so anyone able to
  // create an endpoint could otherwise reach the private API. The consumer
  // group below then gates the stack's own endpoint.
  const endpointService = new aws.ec2.VpcEndpointService(name, {
    acceptanceRequired: false,
    networkLoadBalancerArns: [loadBalancer.arn],
    allowedPrincipals: [connectionPrincipalArn],
    tags: { ...tags, Name: name },
  });

  const consumerSecurityGroup = new aws.ec2.SecurityGroup(
    `${name}-consumer-sg`,
    {
      name: `${name}-consumer-sg`,
      vpcId: sharedVpcId,
      description:
        'Connector PrivateLink endpoint: HTTPS from agent_harness_service and document_storage_service only',
      tags,
    }
  );
  for (const consumer of consumerSecurityGroupIds) {
    new aws.vpc.SecurityGroupIngressRule(
      `${name}-consumer-in-${consumer.name}`,
      {
        securityGroupId: consumerSecurityGroup.id,
        description: `HTTPS from ${consumer.name}`,
        referencedSecurityGroupId: consumer.id,
        ipProtocol: 'tcp',
        fromPort: TLS_PORT,
        toPort: TLS_PORT,
        tags,
      }
    );
  }
  if (tunnel?.groupId) {
    new aws.vpc.SecurityGroupIngressRule(`${name}-consumer-in-tunnel`, {
      securityGroupId: consumerSecurityGroup.id,
      description: 'HTTPS from the dev SSM tunnel box',
      referencedSecurityGroupId: tunnel.groupId,
      ipProtocol: 'tcp',
      fromPort: TLS_PORT,
      toPort: TLS_PORT,
      tags,
    });
  }
  // `-endpoint`: dev's first endpoint was left pending acceptance; the new
  // name replaces it with one the service accepts on creation.
  const consumerEndpoint = new aws.ec2.VpcEndpoint(
    `${name}-consumer-endpoint`,
    {
      vpcId: sharedVpcId,
      serviceName: endpointService.serviceName,
      vpcEndpointType: 'Interface',
      privateDnsEnabled: false,
      subnetIds: coparse_api_vpc_filtered_subnets(
        ZONES.map((zone) => zone.zoneName)
      ),
      securityGroupIds: [consumerSecurityGroup.id],
      tags: { ...tags, Name: `${name}-consumer` },
    }
  );
  new aws.route53.Record(`${name}-private`, {
    zoneId,
    name: hostname,
    type: 'A',
    aliases: [
      {
        name: consumerEndpoint.dnsEntries[0].dnsName,
        zoneId: consumerEndpoint.dnsEntries[0].hostedZoneId,
        evaluateTargetHealth: false,
      },
    ],
  });

  if (tunnelHostname) {
    // Only the end of an SSM port-forward on the caller's own machine.
    new aws.route53.Record(`${name}-tunnel`, {
      zoneId,
      name: tunnelHostname,
      type: 'A',
      records: ['127.0.0.1'],
      ttl: 300,
    });
  }

  return {
    targetGroup,
    loadBalancer,
    securityGroup,
    endpointServiceName: endpointService.serviceName,
    endpointDnsName: consumerEndpoint.dnsEntries[0].dnsName,
    ready: [listener, consumerEndpoint],
  };
}
