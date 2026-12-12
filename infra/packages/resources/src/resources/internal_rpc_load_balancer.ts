import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

type InternalRpcLoadBalancerArgs = {
  vpcId: pulumi.Input<string>;
  subnetIds: pulumi.Input<pulumi.Input<string>[]>;
  dnsName: string;
  port: number;
  callerSecurityGroups: Record<string, pulumi.Input<string>>;
  targetSecurityGroupId: pulumi.Input<string>;
  /**
   * Seconds the NLB waits before dropping connections to a deregistering target.
   * Defaults to `DEREGISTRATION_DELAY_SECONDS` (50s); set to `stopTimeout + 10`
   * for services whose ECS `stopTimeout` exceeds `INTERNAL_RPC_STOP_TIMEOUT_SECONDS`.
   */
  deregistrationDelaySeconds?: number;
  /**
   * How targets register: `'ip'` (the default) for Fargate tasks, `'instance'`
   * for an EC2 Auto Scaling group attached through `targetGroupArns`.
   */
  targetType?: 'ip' | 'instance';
  /**
   * The target group's health check. Defaults to a TCP connect on the traffic
   * port; a service with an HTTP health endpoint on another port passes it
   * here, and must also admit the load balancer's security group on that port
   * (`securityGroupId`).
   */
  healthCheck?: aws.types.input.lb.TargetGroupHealthCheck;
  tags: Record<string, string>;
};

/**
 * How long a stopping task behind this endpoint has before SIGKILL. The RPC
 * server drains accepted calls for up to 30 seconds after SIGTERM.
 */
export const INTERNAL_RPC_STOP_TIMEOUT_SECONDS = 40;

// Outlasts the task's stop timeout, so the NLB never cuts a draining target's
// connections before the task has finished with them.
const DEREGISTRATION_DELAY_SECONDS = INTERNAL_RPC_STOP_TIMEOUT_SECONDS + 10;

/** An internal TCP endpoint that leaves mTLS termination to the service. */
export class InternalRpcLoadBalancer extends pulumi.ComponentResource {
  readonly targetGroup: aws.lb.TargetGroup;
  readonly listener: aws.lb.Listener;
  /** The load balancer's own security group, for extra target ingress rules. */
  readonly securityGroupId: pulumi.Output<string>;
  /** For CloudWatch dimensions (`AWS/NetworkELB`). */
  readonly loadBalancerArnSuffix: pulumi.Output<string>;

  constructor(
    name: string,
    args: InternalRpcLoadBalancerArgs,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('my:components:InternalRpcLoadBalancer', name, {}, opts);
    const parent = { parent: this };
    const { vpcId, subnetIds, dnsName, port, tags } = args;
    const portRange = { ipProtocol: 'tcp', fromPort: port, toPort: port };

    const securityGroup = new aws.ec2.SecurityGroup(
      `${name}-sg`,
      { vpcId, description: 'Internal RPC load balancer', tags },
      parent
    );
    this.securityGroupId = securityGroup.id;
    for (const [caller, callerSgId] of Object.entries(
      args.callerSecurityGroups
    )) {
      new aws.vpc.SecurityGroupIngressRule(
        `${name}-from-${caller}`,
        {
          ...portRange,
          securityGroupId: securityGroup.id,
          referencedSecurityGroupId: callerSgId,
          tags,
        },
        parent
      );
    }
    new aws.vpc.SecurityGroupEgressRule(
      `${name}-to-targets`,
      {
        ...portRange,
        securityGroupId: securityGroup.id,
        referencedSecurityGroupId: args.targetSecurityGroupId,
        tags,
      },
      parent
    );
    new aws.vpc.SecurityGroupIngressRule(
      `${name}-task-ingress`,
      {
        ...portRange,
        securityGroupId: args.targetSecurityGroupId,
        referencedSecurityGroupId: securityGroup.id,
        tags,
      },
      parent
    );

    const loadBalancer = new aws.lb.LoadBalancer(
      name,
      {
        internal: true,
        loadBalancerType: 'network',
        subnets: subnetIds,
        securityGroups: [securityGroup.id],
        enableCrossZoneLoadBalancing: true,
        tags,
      },
      parent
    );
    this.loadBalancerArnSuffix = loadBalancer.arnSuffix;
    this.targetGroup = new aws.lb.TargetGroup(
      `${name}-targets`,
      {
        vpcId,
        targetType: args.targetType ?? 'ip',
        port,
        protocol: 'TCP',
        healthCheck: args.healthCheck ?? {
          protocol: 'TCP',
          port: 'traffic-port',
        },
        deregistrationDelay:
          args.deregistrationDelaySeconds ?? DEREGISTRATION_DELAY_SECONDS,
        tags,
      },
      parent
    );
    this.listener = new aws.lb.Listener(
      `${name}-listener`,
      {
        loadBalancerArn: loadBalancer.arn,
        port,
        protocol: 'TCP',
        defaultActions: [
          { type: 'forward', targetGroupArn: this.targetGroup.arn },
        ],
        tags,
      },
      parent
    );

    // The private zone is scoped to this endpoint and VPC.
    const zone = new aws.route53.Zone(
      `${name}-zone`,
      { name: dnsName, vpcs: [{ vpcId }], tags },
      parent
    );
    new aws.route53.Record(
      `${name}-dns`,
      {
        zoneId: zone.zoneId,
        name: dnsName,
        type: 'A',
        aliases: [
          {
            name: loadBalancer.dnsName,
            zoneId: loadBalancer.zoneId,
            evaluateTargetHealth: false,
          },
        ],
      },
      parent
    );
    this.registerOutputs({});
  }
}
