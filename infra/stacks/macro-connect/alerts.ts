import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';

export function alerts(args: {
  name: string;
  stack: string;
  tags: Record<string, string>;
  host: string;
  albArnSuffix: pulumi.Input<string>;
  targetGroupArnSuffix: pulumi.Input<string>;
  logGroupName: pulumi.Input<string>;
  email: string;
}): { topicArn: pulumi.Output<string> } {
  const { name, stack, tags, host, albArnSuffix, targetGroupArnSuffix } = args;
  const topic = new aws.sns.Topic(`${name}-alerts`, {
    name: `${name}-alerts`,
    tags,
  });
  new aws.sns.TopicSubscription(`${name}-alerts-email`, {
    topic: topic.arn,
    protocol: 'email',
    endpoint: args.email,
  });

  new aws.cloudwatch.MetricAlarm(`${name}-5xx-rate`, {
    name: `${name}-5xx-rate`,
    alarmDescription: pulumi.interpolate`Gateway 5xx responses exceeded 1% on ${host}; inspect ${args.logGroupName}.`,
    comparisonOperator: 'GreaterThanThreshold',
    evaluationPeriods: 1,
    threshold: 1,
    treatMissingData: 'notBreaching',
    metricQueries: [
      {
        id: 'target5xx',
        metric: {
          metricName: 'HTTPCode_Target_5XX_Count',
          namespace: 'AWS/ApplicationELB',
          dimensions: {
            LoadBalancer: albArnSuffix,
            TargetGroup: targetGroupArnSuffix,
          },
          period: 600,
          stat: 'Sum',
        },
        returnData: false,
      },
      {
        id: 'elb5xx',
        metric: {
          metricName: 'HTTPCode_ELB_5XX_Count',
          namespace: 'AWS/ApplicationELB',
          dimensions: { LoadBalancer: albArnSuffix },
          period: 600,
          stat: 'Sum',
        },
        returnData: false,
      },
      {
        id: 'requests',
        metric: {
          metricName: 'RequestCount',
          namespace: 'AWS/ApplicationELB',
          dimensions: { LoadBalancer: albArnSuffix },
          period: 600,
          stat: 'Sum',
        },
        returnData: false,
      },
      {
        id: 'errors',
        expression: 'FILL(target5xx, 0) + FILL(elb5xx, 0)',
        returnData: false,
      },
      // The ALB can generate 5xx responses without a healthy target; those
      // responses may be absent from RequestCount, so count them in total too.
      {
        id: 'total',
        expression: 'FILL(requests, 0) + FILL(elb5xx, 0)',
        returnData: false,
      },
      {
        id: 'rate',
        expression: 'IF(total > 0, 100 * errors / total, 0)',
        label: 'Gateway 5xx rate (%)',
        returnData: true,
      },
    ],
    alarmActions: [topic.arn],
    okActions: [topic.arn],
    tags,
  });

  const namespace = `MacroConnect/${stack}`;
  new aws.cloudwatch.LogMetricFilter(`${name}-refresh-ok`, {
    name: `${name}-refresh-ok`,
    logGroupName: args.logGroupName,
    pattern: '"grant refresh ok"',
    metricTransformation: {
      name: 'GrantRefreshOk',
      namespace,
      value: '1',
      defaultValue: '0',
    },
  });
  new aws.cloudwatch.LogMetricFilter(`${name}-refresh-failed`, {
    name: `${name}-refresh-failed`,
    logGroupName: args.logGroupName,
    pattern: '"grant refresh failed"',
    metricTransformation: {
      name: 'GrantRefreshFailed',
      namespace,
      value: '1',
      defaultValue: '0',
    },
  });
  // A vendor that failed rather than refused logs "grant refresh unavailable"
  // instead, and the sweep tries that grant again every minute: counted as
  // failures, one vendor outage would trip refresh-failures by itself.
  new aws.cloudwatch.LogMetricFilter(`${name}-refresh-unavailable`, {
    name: `${name}-refresh-unavailable`,
    logGroupName: args.logGroupName,
    pattern: '"grant refresh unavailable"',
    metricTransformation: {
      name: 'GrantRefreshUnavailable',
      namespace,
      value: '1',
      defaultValue: '0',
    },
  });
  // Grants actually failing: the vendor ended them (needs reauth) or Connect
  // failed. A vendor that's down is the two alarms after this one.
  new aws.cloudwatch.MetricAlarm(`${name}-refresh-failures`, {
    name: `${name}-refresh-failures`,
    alarmDescription: pulumi.interpolate`Grant refresh failures exceeded 5% in ${stack}; inspect ${args.logGroupName} for "grant refresh failed".`,
    comparisonOperator: 'GreaterThanThreshold',
    evaluationPeriods: 1,
    threshold: 5,
    treatMissingData: 'notBreaching',
    metricQueries: [
      {
        id: 'ok',
        metric: {
          metricName: 'GrantRefreshOk',
          namespace,
          period: 3600,
          stat: 'Sum',
        },
        returnData: false,
      },
      {
        id: 'failed',
        metric: {
          metricName: 'GrantRefreshFailed',
          namespace,
          period: 3600,
          stat: 'Sum',
        },
        returnData: false,
      },
      // An hour with no refreshes emits no datapoints; FILL turns it into a
      // 0% rate, so the alarm returns to OK instead of holding ALARM forever.
      {
        id: 'okFilled',
        expression: 'FILL(ok, 0)',
        returnData: false,
      },
      {
        id: 'failedFilled',
        expression: 'FILL(failed, 0)',
        returnData: false,
      },
      {
        id: 'rate',
        expression:
          'IF(okFilled + failedFilled > 0, 100 * failedFilled / (okFilled + failedFilled), 0)',
        label: 'Grant refresh failure rate (%)',
        returnData: true,
      },
    ],
    alarmActions: [topic.arn],
    okActions: [topic.arn],
    tags,
  });

  const unavailable: Omit<aws.cloudwatch.MetricAlarmArgs, 'evaluationPeriods'> =
    {
      metricName: 'GrantRefreshUnavailable',
      namespace,
      period: 3600,
      statistic: 'Sum',
      comparisonOperator: 'GreaterThanThreshold',
      treatMissingData: 'notBreaching',
      alarmActions: [topic.arn],
      okActions: [topic.arn],
      tags,
    };
  // One grant behind an outage is tried about 60 times an hour, so a blip
  // stays quiet; a vendor still failing after six hours is worth a look.
  new aws.cloudwatch.MetricAlarm(`${name}-refresh-unavailable`, {
    ...unavailable,
    name: `${name}-refresh-unavailable`,
    alarmDescription: pulumi.interpolate`A vendor has failed grant refreshes every hour for 6 hours in ${stack}; inspect ${args.logGroupName} for "grant refresh unavailable".`,
    evaluationPeriods: 6,
    datapointsToAlarm: 6,
    threshold: 0,
  });
  // Many grants stuck at once (about ten, at a try a minute each): a broad
  // outage, or Connect unable to reach vendors at all.
  new aws.cloudwatch.MetricAlarm(`${name}-refresh-unavailable-broad`, {
    ...unavailable,
    name: `${name}-refresh-unavailable-broad`,
    alarmDescription: pulumi.interpolate`More than 600 grant refreshes found their vendor unavailable in an hour in ${stack}; inspect ${args.logGroupName} for "grant refresh unavailable".`,
    evaluationPeriods: 1,
    threshold: 600,
  });

  const health = new aws.route53.HealthCheck(`${name}-health`, {
    fqdn: host,
    type: 'HTTPS',
    port: 443,
    resourcePath: '/health',
    requestInterval: 30,
    failureThreshold: 3,
    tags,
  });
  // Route 53 publishes HealthCheckStatus only in us-east-1, this stack's region.
  new aws.cloudwatch.MetricAlarm(`${name}-health-down`, {
    name: `${name}-health-down`,
    alarmDescription: `The public health check is down on ${host}; run curl https://${host}/health.`,
    namespace: 'AWS/Route53',
    metricName: 'HealthCheckStatus',
    dimensions: { HealthCheckId: health.id },
    statistic: 'Minimum',
    period: 60,
    evaluationPeriods: 2,
    comparisonOperator: 'LessThanThreshold',
    threshold: 1,
    treatMissingData: 'breaching',
    alarmActions: [topic.arn],
    okActions: [topic.arn],
    tags,
  });

  return { topicArn: topic.arn };
}
