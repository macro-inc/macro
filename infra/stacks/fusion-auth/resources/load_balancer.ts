import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import type { Output } from '@pulumi/pulumi';
import { DEFAULT_TARGET_GROUP_HEALTH_CHECK } from '../../../packages/resources';
import { MACRO_SUBDOMAIN_CERT, stack } from './shared';

export function serviceLoadBalancer(
  parent: pulumi.ComponentResource,
  {
    serviceName,
    serviceContainerPort,
    healthCheckPath,
    hostHeader,
    hostRuleImportId,
    vpc,
    albSecurityGroupId,
    isPrivate,
    tags,
    idleTimeout,
    healthCheck,
    deregistrationDelay,
  }: {
    serviceName: string;
    serviceContainerPort: number;
    healthCheckPath: string;
    // The only Host header the HTTPS listener forwards; any other gets a 403.
    hostHeader: string;
    // ARN of the existing host rule, adopted on the first deploy that
    // declares it (a new rule at the same priority would fail to create).
    hostRuleImportId?: string;
    vpc: {
      vpcId: Output<any> | string;
      publicSubnetIds: Output<any> | string[];
      privateSubnetIds: Output<any> | string[];
    };
    albSecurityGroupId: Output<string> | string;
    isPrivate?: boolean;
    tags: { [key: string]: string };
    idleTimeout?: number;
    healthCheck?: Partial<aws.types.input.lb.TargetGroupHealthCheck>;
    deregistrationDelay?: number;
  }
) {
  const targetGroup = new aws.alb.TargetGroup(
    `${serviceName}-tg-${stack}`,
    {
      name: `${serviceName}-tg-${stack}`,
      deregistrationDelay: deregistrationDelay ?? 60,
      port: serviceContainerPort,
      protocol: 'HTTP',
      targetType: 'ip',
      vpcId: vpc.vpcId,
      healthCheck: {
        path: healthCheckPath,
        protocol: 'HTTP',
        ...DEFAULT_TARGET_GROUP_HEALTH_CHECK,
        ...healthCheck,
      },
      tags,
    },
    { parent }
  );

  const lb = new aws.lb.LoadBalancer(
    `${serviceName}-alb-${stack}`,
    {
      name: `${serviceName}-alb-${stack}`,
      internal: isPrivate ? true : false,
      loadBalancerType: 'application',
      securityGroups: [albSecurityGroupId],
      subnets: isPrivate ? vpc.privateSubnetIds : vpc.publicSubnetIds,
      enableDeletionProtection: stack === 'prod',
      // default is 60 seconds, can be up to 4000 seconds
      idleTimeout,
      accessLogs: {
        bucket: 'macro-alb-logging',
        enabled: stack === 'prod',
        prefix: `${serviceName}-${stack}`,
      },
      tags,
    },
    { parent }
  );

  const listener = new aws.lb.Listener(
    `${serviceName}-lsn-${stack}`,
    {
      loadBalancerArn: lb.arn,
      port: 443,
      protocol: 'HTTPS',
      sslPolicy: 'ELBSecurityPolicy-TLS13-1-2-2021-06',
      certificateArn: MACRO_SUBDOMAIN_CERT,
      tags,
      // Requests are forwarded only by the host rule below, so a request
      // that reaches the balancer by its AWS DNS name or IP is refused.
      defaultActions: [
        {
          type: 'fixed-response',
          fixedResponse: {
            contentType: 'text/plain',
            messageBody: 'forbidden',
            statusCode: '403',
          },
        },
      ],
    },
    { parent }
  );

  new aws.lb.ListenerRule(
    `${serviceName}-lsn-host-${stack}`,
    {
      listenerArn: listener.arn,
      priority: 5,
      conditions: [{ hostHeader: { values: [hostHeader] } }],
      actions: [{ type: 'forward', targetGroupArn: targetGroup.arn }],
    },
    { parent, import: hostRuleImportId }
  );

  new aws.lb.Listener(
    `${serviceName}-httplsn-${stack}`,
    {
      loadBalancerArn: lb.arn,
      port: 80,
      protocol: 'HTTP',
      tags,
      defaultActions: [
        {
          redirect: {
            port: '443',
            statusCode: 'HTTP_301',
            protocol: 'HTTPS',
          },
          type: 'redirect',
        },
      ],
    },
    { parent }
  );

  return { targetGroup, lb, listener };
}
