// The account vault's in-account alarms: an SNS topic that CloudWatch alarms
// and EventBridge rules publish to. CloudWatch can't notify another account's
// topic, and nothing subscribes to this one yet (README "Still to build").
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { OPENBAO_ACCOUNT_ID } from './account';
import { BASE_NAME } from './constants';

/** Changes to the seal key that EventBridge reports to the alarm topic. */
const SEAL_KEY_ALARM_EVENTS = [
  'CreateGrant',
  'PutKeyPolicy',
  'ScheduleKeyDeletion',
  'DisableKey',
  'DisableKeyRotation',
];
/** Losing the active leader or an in-service node for this long raises an alarm. */
const ALARM_MINUTES = 5;

export function createAlarms(args: {
  name: string;
  clusterName: string;
  stack: string;
  sealKeyArn: pulumi.Input<string>;
  backupVaultName: pulumi.Input<string>;
  loadBalancerArnSuffix: pulumi.Input<string>;
  targetGroupArnSuffix: pulumi.Input<string>;
  nodeGroups: { nodeId: string; groupName: pulumi.Input<string> }[];
  tags: Record<string, string>;
  inAccount: { provider: aws.Provider; parent: pulumi.Resource };
}) {
  const { name, clusterName, tags, inAccount } = args;

  // CloudWatch alarms notify only topics in their own account. Subscribing this
  // topic to on-call is a follow-up (README "Moving the vault to the OpenBao
  // account").
  const alarmTopic = new aws.sns.Topic(
    `${name}-alarms`,
    { name: `${BASE_NAME}-alarms-${args.stack}`, tags },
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
          resources: { ARN: [args.sealKeyArn] },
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
          backupVaultName: [args.backupVaultName],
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
      name: `${BASE_NAME}-unhealthy-${args.stack}`,
      namespace: 'AWS/NetworkELB',
      metricName: 'HealthyHostCount',
      statistic: 'Minimum',
      period: 60,
      evaluationPeriods: ALARM_MINUTES,
      threshold: 1,
      comparisonOperator: 'LessThanThreshold',
      treatMissingData: 'breaching',
      dimensions: {
        LoadBalancer: args.loadBalancerArnSuffix,
        TargetGroup: args.targetGroupArnSuffix,
      },
      alarmDescription:
        'No active OpenBao leader is healthy behind the NLB (leader loss, Raft quorum loss, or all nodes down or sealed).',
      alarmActions: [alarmTopic.arn],
      okActions: [alarmTopic.arn],
      tags,
    },
    inAccount
  );
  args.nodeGroups.forEach(({ nodeId, groupName }, index) => {
    new aws.cloudwatch.MetricAlarm(
      `${name}-node-${index}-down-alarm`,
      {
        name: `${nodeId}-no-instance`,
        namespace: 'AWS/AutoScaling',
        metricName: 'GroupInServiceInstances',
        statistic: 'Minimum',
        period: 60,
        evaluationPeriods: ALARM_MINUTES,
        threshold: 1,
        comparisonOperator: 'LessThanThreshold',
        treatMissingData: 'breaching',
        dimensions: { AutoScalingGroupName: groupName },
        alarmDescription: `OpenBao node ${nodeId} has no instance in service: none launched, or none started OpenBao within the launch hook's timeout.`,
        alarmActions: [alarmTopic.arn],
        okActions: [alarmTopic.arn],
        tags,
      },
      inAccount
    );
  });
}
