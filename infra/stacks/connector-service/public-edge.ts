import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import {
  CERTIFICATE_VALIDATION_TIMEOUT,
  HTTP_PORT,
  PUBLIC_PATHS,
  PUBLIC_PORT,
  RATE_LIMIT_PER_5_MINUTES,
  RATE_LIMITED_PATH_PREFIXES,
  TLS_PORT,
  WAF_LOG_RETENTION_DAYS,
} from './constants';
import {
  CLOUDWATCH_KINESIS_STREAM_ROLE_ARN,
  DATADOG_KINESIS_FIREHOSE_STREAM_ARN,
} from '../../packages/shared';
import type { Network } from './network';

export type PublicEdge = {
  targetGroup: aws.lb.TargetGroup;
  loadBalancer: aws.lb.LoadBalancer;
  /** The ALB's group; the task group admits it on PUBLIC_PORT. */
  securityGroup: aws.ec2.SecurityGroup;
  webAcl: aws.wafv2.WebAcl;
  /** The target group is attached to the ALB once these exist. */
  ready: pulumi.Resource[];
};

/**
 * `Strict-Transport-Security` on the public listener's responses: a year,
 * this host only (as the website's and link-sharing's CloudFront policies).
 */
export const STRICT_TRANSPORT_SECURITY = 'max-age=31536000';

/** Headers whose values never reach the WAF logs. */
const SENSITIVE_HEADERS = ['authorization', 'cookie'] as const;

const visibilityConfig = (metricName: string) => ({
  cloudwatchMetricsEnabled: true,
  metricName,
  sampledRequestsEnabled: false,
});

const managedRule = (
  name: string,
  priority: number,
  managedRuleGroupStatement: aws.types.input.wafv2.WebAclRuleStatementManagedRuleGroupStatement
): aws.types.input.wafv2.WebAclRule => ({
  name,
  priority,
  overrideAction: { none: {} },
  statement: { managedRuleGroupStatement },
  visibilityConfig: visibilityConfig(name),
});

/** `^(/connect/|/v1/oauth/)`: the paths the rate limit counts. */
export function rateLimitedPathRegex(): string {
  const escaped = RATE_LIMITED_PATH_PREFIXES.map((prefix) =>
    prefix.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  );
  return `^(${escaped.join('|')})`;
}

/**
 * The web ACL's rules: the AWS managed groups cloud-storage-service runs, and
 * a per-IP rate limit on the connect and OAuth paths.
 */
export function webAclRules(name: string): aws.types.input.wafv2.WebAclRule[] {
  return [
    {
      name: `${name}-rate-limit`,
      priority: 0,
      action: { block: {} },
      statement: {
        rateBasedStatement: {
          limit: RATE_LIMIT_PER_5_MINUTES,
          evaluationWindowSec: 300,
          aggregateKeyType: 'IP',
          // One regex: a rate rule's scope-down can't nest an OR here.
          scopeDownStatement: {
            regexMatchStatement: {
              fieldToMatch: { uriPath: {} },
              regexString: rateLimitedPathRegex(),
              // Decoded and normalised first, so `/%63onnect/x` and
              // `/health/../connect/x` count as `/connect/x`.
              textTransformations: [
                { priority: 0, type: 'URL_DECODE' },
                { priority: 1, type: 'NORMALIZE_PATH' },
              ],
            },
          },
        },
      },
      visibilityConfig: visibilityConfig(`${name}-rate-limit`),
    },
    managedRule('AWS-AWSManagedRulesAmazonIpReputationList', 1, {
      name: 'AWSManagedRulesAmazonIpReputationList',
      vendorName: 'AWS',
    }),
    managedRule('AWS-AWSManagedRulesBotControlRuleSet', 2, {
      name: 'AWSManagedRulesBotControlRuleSet',
      vendorName: 'AWS',
      managedRuleGroupConfigs: [
        {
          awsManagedRulesBotControlRuleSet: {
            inspectionLevel: 'COMMON',
            enableMachineLearning: false,
          },
        },
      ],
      // As cloud-storage-service, plus data centers: authorization servers
      // fetch `/v1/oauth/client-metadata.json` from their own servers, and
      // vendors' redirects and webhooks come from cloud hosts.
      ruleActionOverrides: [
        'SignalNonBrowserUserAgent',
        'CategoryHttpLibrary',
        'SignalKnownBotDataCenter',
      ].map((rule) => ({ name: rule, actionToUse: { count: {} } })),
    }),
    managedRule('AWS-AWSManagedRulesKnownBadInputsRuleSet', 3, {
      name: 'AWSManagedRulesKnownBadInputsRuleSet',
      vendorName: 'AWS',
    }),
    managedRule('AWS-AWSManagedRulesSQLiRuleSet', 4, {
      name: 'AWSManagedRulesSQLiRuleSet',
      vendorName: 'AWS',
    }),
  ];
}

/**
 * The public edge, serving only the hosted pages: an internet-facing ALB in
 * the public subnets behind a WAF web ACL, one ACM certificate for every name
 * in `hostnames` (validated by records it doesn't own) and the optional
 * `served` host, HTTP redirected to HTTPS, and only PUBLIC_PATHS forwarded to
 * the tasks' PUBLIC_PORT; anything else is a 404 at the listener.
 *
 * It creates no DNS record at all for `hostnames` (the OAuth identity hosts):
 * not their own (which names point here, and when, is a separate cutover
 * step) and not the certificate's validation records (they exist already; see
 * below). Only `served` (dev's additive deploy) gets records, both made here
 * in its zone: its validation record and an alias to the ALB.
 */
export function createPublicEdge(args: {
  name: string;
  network: Network;
  hostnames: string[];
  /** A host this stack owns outright, in the public `macro.com` zone. */
  served?: { hostname: string; zoneId: pulumi.Input<string> };
  tags: Record<string, string>;
}): PublicEdge {
  const { name, network, hostnames, served, tags } = args;
  const [primary, ...aliases] = hostnames;

  const certificate = new aws.acm.Certificate(`${name}-public`, {
    domainName: primary,
    subjectAlternativeNames: served ? [...aliases, served.hostname] : aliases,
    validationMethod: 'DNS',
    tags,
  });
  const validationOption = (host: string) =>
    certificate.domainValidationOptions.apply((options) => {
      const match = options.find((o) => o.domainName === host);
      if (!match) {
        throw new Error(`no ACM validation option for ${host}`);
      }
      return match;
    });
  // No validation records for `hostnames`: ACM's validation CNAME for a name
  // is the same for every certificate in the account, and these names'
  // records already exist, owned by the stack that serves the hosts today
  // (old Macro Connect, `macro-connect-<stack>`). Making them again would
  // fight that stack over one record (and `allowOverwrite` would let this
  // stack's destroy delete it). The validation only waits for the existing
  // records, and fails in minutes, not ACM's 75, if one is missing (README:
  // Public edge). The served host is new: its record is this stack's.
  const servedValidation = served && validationOption(served.hostname);
  const servedValidationRecord =
    served &&
    servedValidation &&
    new aws.route53.Record(`${name}-served-validation`, {
      zoneId: served.zoneId,
      name: servedValidation.resourceRecordName,
      type: servedValidation.resourceRecordType,
      records: [servedValidation.resourceRecordValue],
      ttl: 300,
    });
  const validatedCertificate = new aws.acm.CertificateValidation(
    `${name}-public`,
    {
      certificateArn: certificate.arn,
      validationRecordFqdns: [
        ...hostnames.map((host) => validationOption(host).resourceRecordName),
        ...(servedValidationRecord ? [servedValidationRecord.fqdn] : []),
      ],
    },
    { customTimeouts: { create: CERTIFICATE_VALIDATION_TIMEOUT } }
  );

  const securityGroup = new aws.ec2.SecurityGroup(`${name}-alb-sg`, {
    name: `${name}-alb-sg`,
    vpcId: network.vpcId,
    description:
      'Connector public ALB: HTTP(S) from the internet, the tasks out',
    tags,
  });
  for (const port of [HTTP_PORT, TLS_PORT]) {
    new aws.vpc.SecurityGroupIngressRule(`${name}-alb-in-${port}`, {
      securityGroupId: securityGroup.id,
      description: `Port ${port} from the internet`,
      cidrIpv4: '0.0.0.0/0',
      ipProtocol: 'tcp',
      fromPort: port,
      toPort: port,
      tags,
    });
  }

  const loadBalancer = new aws.lb.LoadBalancer(
    `${name}-alb`,
    {
      name: `${name}-alb`,
      internal: false,
      loadBalancerType: 'application',
      subnets: network.publicSubnetIds,
      securityGroups: [securityGroup.id],
      dropInvalidHeaderFields: true,
      tags,
    },
    { dependsOn: network.publicReady }
  );
  const targetGroup = new aws.lb.TargetGroup(`${name}-public`, {
    name: `${name}-public`,
    vpcId: network.vpcId,
    targetType: 'ip',
    protocol: 'HTTP',
    port: PUBLIC_PORT,
    deregistrationDelay: 30,
    healthCheck: {
      protocol: 'HTTP',
      path: '/health',
      matcher: '200',
      interval: 15,
      timeout: 5,
      healthyThreshold: 2,
      unhealthyThreshold: 3,
    },
    tags,
  });
  const https = new aws.lb.Listener(`${name}-public-https`, {
    loadBalancerArn: loadBalancer.arn,
    port: TLS_PORT,
    protocol: 'HTTPS',
    sslPolicy: 'ELBSecurityPolicy-TLS13-1-2-2021-06',
    certificateArn: validatedCertificate.certificateArn,
    // On the listener's own responses (its 404s) too; the service sends
    // the same. No includeSubDomains: the hosts sit under a shared parent.
    routingHttpResponseStrictTransportSecurityHeaderValue:
      STRICT_TRANSPORT_SECURITY,
    defaultActions: [
      {
        type: 'fixed-response',
        fixedResponse: {
          contentType: 'text/plain',
          statusCode: '404',
          messageBody: 'Not Found',
        },
      },
    ],
    tags,
  });
  const forward = new aws.lb.ListenerRule(`${name}-public-paths`, {
    listenerArn: https.arn,
    priority: 10,
    conditions: [{ pathPattern: { values: [...PUBLIC_PATHS] } }],
    actions: [{ type: 'forward', targetGroupArn: targetGroup.arn }],
    tags,
  });
  new aws.lb.Listener(`${name}-public-http`, {
    loadBalancerArn: loadBalancer.arn,
    port: HTTP_PORT,
    protocol: 'HTTP',
    defaultActions: [
      {
        type: 'redirect',
        redirect: {
          protocol: 'HTTPS',
          port: `${TLS_PORT}`,
          statusCode: 'HTTP_301',
        },
      },
    ],
    tags,
  });

  const webAcl = new aws.wafv2.WebAcl(`${name}-waf`, {
    name: `${name}-waf`,
    description: 'Connector public pages',
    scope: 'REGIONAL',
    defaultAction: { allow: {} },
    // OAuth codes and states travel in query strings: keep them out of the
    // WAF's logs and sampled requests.
    dataProtectionConfig: {
      dataProtections: [
        { action: 'SUBSTITUTION', field: { fieldType: 'BODY' } },
        { action: 'SUBSTITUTION', field: { fieldType: 'QUERY_STRING' } },
        {
          action: 'SUBSTITUTION',
          field: {
            fieldType: 'SINGLE_HEADER',
            fieldKeys: [...SENSITIVE_HEADERS],
          },
        },
      ],
    },
    rules: webAclRules(name),
    visibilityConfig: visibilityConfig(`${name}-waf`),
    tags,
  });
  new aws.wafv2.WebAclAssociation(`${name}-waf`, {
    resourceArn: loadBalancer.arn,
    webAclArn: webAcl.arn,
  });

  // WAF delivers only to a log group named `aws-waf-logs-*`.
  const wafLogGroup = new aws.cloudwatch.LogGroup(`${name}-waf`, {
    name: `aws-waf-logs-${name}`,
    retentionInDays: WAF_LOG_RETENTION_DAYS,
    tags,
  });
  const wafLogging = new aws.wafv2.WebAclLoggingConfiguration(`${name}-waf`, {
    resourceArn: webAcl.arn,
    logDestinationConfigs: [wafLogGroup.arn],
    loggingFilter: {
      defaultBehavior: 'DROP',
      filters: [
        {
          behavior: 'KEEP',
          requirement: 'MEETS_ANY',
          conditions: [
            { actionCondition: { action: 'BLOCK' } },
            { actionCondition: { action: 'CHALLENGE' } },
          ],
        },
      ],
    },
    redactedFields: [
      ...SENSITIVE_HEADERS.map((header) => ({
        singleHeader: { name: header },
      })),
      { queryString: {} },
      // `/connect/{session}`: the session ID is the flow's bearer capability.
      { uriPath: {} },
    ],
  });
  // Blocked and challenged requests on to Datadog, as every log group's.
  new aws.cloudwatch.LogSubscriptionFilter(
    `${name}-waf-datadog`,
    {
      name: `${name}-waf-datadog`,
      logGroup: wafLogGroup.name,
      destinationArn: DATADOG_KINESIS_FIREHOSE_STREAM_ARN,
      roleArn: CLOUDWATCH_KINESIS_STREAM_ROLE_ARN,
      filterPattern: '',
    },
    { dependsOn: [wafLogging] }
  );

  if (served) {
    new aws.route53.Record(`${name}-served`, {
      zoneId: served.zoneId,
      name: served.hostname,
      type: 'A',
      aliases: [
        {
          name: loadBalancer.dnsName,
          zoneId: loadBalancer.zoneId,
          evaluateTargetHealth: false,
        },
      ],
    });
  }

  return {
    targetGroup,
    loadBalancer,
    securityGroup,
    webAcl,
    ready: [forward],
  };
}
