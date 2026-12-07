// What makes the same-account choice auditable: a change to either boundary
// key or to a connector role pages. EventBridge matches the CloudTrail events;
// a CloudWatch alarm on each rule's matches notifies CLOUD_TRAIL_SNS_TOPIC_ARN,
// the path every service's alarms page through (as `EcsDeploymentFailureAlarm`
// does, so the shared topic's policy needs no EventBridge statement).
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { CLOUD_TRAIL_SNS_TOPIC_ARN, stack } from '../../packages/shared';
import { keyAdministrators, ROLE_PATH, roleNames } from './iam';
import { REPLICA_REGION } from './keys';

const CLOUDTRAIL_API_CALL = 'AWS API Call via CloudTrail';

/** Key events that change who can use a key, or whether it exists. */
export const KEY_EVENT_NAMES = [
  'CancelKeyDeletion',
  'CreateAlias',
  'CreateGrant',
  'DeleteAlias',
  'DeleteImportedKeyMaterial',
  'DisableKey',
  'DisableKeyRotation',
  'ImportKeyMaterial',
  'PutKeyPolicy',
  'ReplicateKey',
  'RetireGrant',
  'RevokeGrant',
  'ScheduleKeyDeletion',
  'UpdateAlias',
  'UpdatePrimaryRegion',
];

/** Role events that change what a connector role may do or who may assume it. */
export const ROLE_EVENT_NAMES = [
  'AttachRolePolicy',
  'DeleteRole',
  'DeleteRolePermissionsBoundary',
  'DeleteRolePolicy',
  'DetachRolePolicy',
  'PutRolePermissionsBoundary',
  'PutRolePolicy',
  'UpdateAssumeRolePolicy',
  'UpdateRole',
];

/** Events that change the permissions boundary itself. */
export const POLICY_EVENT_NAMES = [
  'CreatePolicyVersion',
  'DeletePolicy',
  'DeletePolicyVersion',
  'SetDefaultPolicyVersion',
];

/**
 * A multi-Region key's replica has the same ID in another region; its policy
 * can be changed there on its own, so its ARN is watched too.
 */
export function withReplicaArns(keyArns: string[]): string[] {
  const replicas = keyArns
    .filter((arn) => /:key\/mrk-/.test(arn))
    .map((arn) => arn.replace(/^(arn:aws:kms:)[^:]+:/, `$1${REPLICA_REGION}:`));
  return [...keyArns, ...replicas];
}

export function keyEventPattern(keyArns: string[]) {
  return {
    source: ['aws.kms'],
    'detail-type': [CLOUDTRAIL_API_CALL],
    detail: {
      eventSource: ['kms.amazonaws.com'],
      eventName: KEY_EVENT_NAMES,
      resources: { ARN: keyArns },
    },
  };
}

export function roleEventPattern(roleNameList: string[]) {
  return {
    source: ['aws.iam'],
    'detail-type': [CLOUDTRAIL_API_CALL],
    detail: {
      eventSource: ['iam.amazonaws.com'],
      eventName: ROLE_EVENT_NAMES,
      requestParameters: { roleName: roleNameList },
    },
  };
}

export function policyEventPattern(policyArns: string[]) {
  return {
    source: ['aws.iam'],
    'detail-type': [CLOUDTRAIL_API_CALL],
    detail: {
      eventSource: ['iam.amazonaws.com'],
      eventName: POLICY_EVENT_NAMES,
      requestParameters: { policyArn: policyArns },
    },
  };
}

function alertOn(
  name: string,
  description: string,
  eventPattern: pulumi.Input<string>,
  tags: Record<string, string>
) {
  const rule = new aws.cloudwatch.EventRule(name, {
    name: `${name}-${stack}`,
    description,
    eventPattern,
    tags,
  });
  new aws.cloudwatch.MetricAlarm(`${name}-alarm`, {
    name: `${name}-${stack}`,
    alarmDescription: `[${stack.toUpperCase()}] ${description}. See CloudTrail for who and what.`,
    namespace: 'AWS/Events',
    metricName: 'TriggeredRules',
    dimensions: { RuleName: rule.name },
    statistic: 'Sum',
    period: 60,
    evaluationPeriods: 1,
    threshold: 0,
    comparisonOperator: 'GreaterThanThreshold',
    treatMissingData: 'notBreaching',
    alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
    tags,
  });
  return rule;
}

export function createKeyAlerts(args: {
  tags: Record<string, string>;
  keyArns: pulumi.Input<string>[];
  roleNames: pulumi.Input<string>[];
}): void {
  const { tags } = args;
  const { accountId } = keyAdministrators();
  const region = aws.config.requireRegion();
  const keyArns = pulumi.all(args.keyArns).apply(withReplicaArns);

  alertOn(
    'connector-key-change',
    'A connector KMS key policy, grant, alias or state changed',
    keyArns.apply((arns) => JSON.stringify(keyEventPattern(arns))),
    tags
  );
  alertOn(
    'connector-role-change',
    'A connector IAM role or its boundary attachment changed',
    pulumi
      .all(args.roleNames)
      .apply((names) => JSON.stringify(roleEventPattern(names))),
    tags
  );
  const boundaryArn = pulumi.interpolate`arn:aws:iam::${accountId}:policy${ROLE_PATH}${roleNames(stack).boundary}`;
  alertOn(
    'connector-boundary-change',
    'The connector permissions boundary policy changed',
    boundaryArn.apply((arn) => JSON.stringify(policyEventPattern([arn]))),
    tags
  );

  // The replica's events land in its own region: forward them to this
  // region's default bus, where the key rule above matches them.
  const defaultBusArn = pulumi.interpolate`arn:aws:events:${region}:${accountId}:event-bus/default`;
  const forwardRole = new aws.iam.Role('connector-key-events-forward', {
    name: `connector-service-events-forward-${stack}`,
    path: ROLE_PATH,
    description: `Forwards ${REPLICA_REGION} connector key events to ${region}`,
    assumeRolePolicy: pulumi.jsonStringify({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Principal: { Service: 'events.amazonaws.com' },
          Action: 'sts:AssumeRole',
          Condition: { StringEquals: { 'aws:SourceAccount': accountId } },
        },
      ],
    }),
    tags,
  });
  new aws.iam.RolePolicy('connector-key-events-forward', {
    role: forwardRole.name,
    name: 'put-events',
    policy: pulumi.jsonStringify({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Action: 'events:PutEvents',
          Resource: defaultBusArn,
        },
      ],
    }),
  });
  const replicaRule = new aws.cloudwatch.EventRule(
    'connector-key-change-replica',
    {
      region: REPLICA_REGION,
      name: `connector-key-change-${stack}`,
      description: `Forwards connector key changes in ${REPLICA_REGION} to ${region}`,
      eventPattern: keyArns.apply((arns) =>
        JSON.stringify(keyEventPattern(arns))
      ),
      tags,
    }
  );
  new aws.cloudwatch.EventTarget('connector-key-change-replica-forward', {
    region: REPLICA_REGION,
    rule: replicaRule.name,
    arn: defaultBusArn,
    roleArn: forwardRole.arn,
  });
}
