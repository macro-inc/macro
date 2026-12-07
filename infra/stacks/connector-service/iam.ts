// The connector's IAM: its three roles under one permissions boundary, the
// principals allowed to administer its keys, and the task role's
// least-privilege access to its keys, secrets and audit log group.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';
import { grafanaIngestSecretArn } from '../../packages/shared/src/grafana_telemetry';

/** Every role here takes this path, so its ARN is `role/connector-service/<name>`. */
export const ROLE_PATH = '/connector-service/';

/**
 * The IAM Identity Center permission set that may administer the connector's
 * keys and read its secrets in an emergency. Its role sits under an
 * SSO-generated path with a random suffix, so it is matched by pattern.
 */
export const BREAK_GLASS_PERMISSION_SET = 'ConnectorBreakGlass';

/** The fixed names the stack, runbooks and monitors share. */
export function roleNames(stackName: string) {
  return {
    task: `connector-service-task-${stackName}`,
    execution: `connector-service-exec-${stackName}`,
    migration: `connector-service-migrate-${stackName}`,
    boundary: `connector-service-boundary-${stackName}`,
  };
}

/** The KMS encryption context the vault's every call carries (`connector_outbound::vault`). */
export const VAULT_CONTEXT = {
  /** `PURPOSE`: never changes, or stored credentials stop opening. */
  purposeKey: 'macro:purpose',
  purpose: 'connector-credential',
  /** `USER` and `CONNECTION`: the user's SHA-256 and the connection's ID. */
  requiredKeys: ['macro:purpose', 'macro:user-sha256', 'macro:connection-id'],
} as const;

/**
 * Who may administer the connector's keys (key policy, grants, deletion):
 * the identity CI deploys as (`connector-service:deployPrincipalArn`, data:
 * the main account's deploy pipeline signs in with stored access keys, so no
 * role ARN is derivable here) and the break-glass permission set.
 */
export function keyAdministrators() {
  const accountId = aws.getCallerIdentityOutput().accountId;
  const deployPrincipalArn = new pulumi.Config('connector-service').require(
    'deployPrincipalArn'
  );
  return {
    accountId,
    accountRootArn: pulumi.interpolate`arn:aws:iam::${accountId}:root`,
    deployPrincipalArn,
    breakGlassRolePattern: pulumi.interpolate`arn:aws:iam::${accountId}:role/aws-reserved/sso.amazonaws.com/*AWSReservedSSO_${BREAK_GLASS_PERMISSION_SET}_*`,
  };
}

function ecsTaskTrust(accountId: pulumi.Input<string>) {
  return pulumi.jsonStringify({
    Version: '2012-10-17',
    Statement: [
      {
        Effect: 'Allow',
        Principal: { Service: 'ecs-tasks.amazonaws.com' },
        Action: 'sts:AssumeRole',
        // Only ECS acting for this account (confused deputy).
        Condition: { StringEquals: { 'aws:SourceAccount': accountId } },
      },
    ],
  });
}

/**
 * The most any connector role can ever do, whatever is attached to it: use
 * (never administer) KMS keys, read secrets, write logs and pull images. No
 * IAM, no STS, no key policy or grant changes, no deletion.
 */
export function boundaryDocument(args: {
  accountId: pulumi.Input<string>;
  region: string;
}) {
  const { accountId, region } = args;
  return pulumi.jsonStringify({
    Version: '2012-10-17',
    Statement: [
      {
        Sid: 'UseKeys',
        Effect: 'Allow',
        Action: [
          'kms:Decrypt',
          'kms:GenerateDataKey',
          'kms:GetPublicKey',
          'kms:DescribeKey',
        ],
        Resource: pulumi.interpolate`arn:aws:kms:${region}:${accountId}:key/*`,
      },
      {
        Sid: 'ReadSecrets',
        Effect: 'Allow',
        Action: ['secretsmanager:GetSecretValue'],
        Resource: pulumi.interpolate`arn:aws:secretsmanager:${region}:${accountId}:secret:*`,
      },
      {
        Sid: 'WriteLogs',
        Effect: 'Allow',
        Action: [
          'logs:CreateLogGroup',
          'logs:CreateLogStream',
          'logs:DescribeLogStreams',
          'logs:PutLogEvents',
        ],
        Resource: pulumi.interpolate`arn:aws:logs:${region}:${accountId}:log-group:*`,
      },
      {
        Sid: 'PullImages',
        Effect: 'Allow',
        Action: [
          'ecr:GetAuthorizationToken',
          'ecr:BatchCheckLayerAvailability',
          'ecr:GetDownloadUrlForLayer',
          'ecr:BatchGetImage',
        ],
        Resource: '*',
      },
    ],
  });
}

export function createRoles(args: {
  tags: Record<string, string>;
  dopplerSyncSecretArn: pulumi.Input<string>;
}): {
  taskRole: aws.iam.Role;
  executionRole: aws.iam.Role;
  migrationRole: aws.iam.Role;
  boundaryPolicyArn: pulumi.Output<string>;
} {
  const { tags } = args;
  const names = roleNames(stack);
  const region = aws.config.requireRegion();
  const { accountId } = keyAdministrators();

  const boundary = new aws.iam.Policy('connector-boundary', {
    name: names.boundary,
    path: ROLE_PATH,
    description: 'The most a connector-service role may do',
    policy: boundaryDocument({ accountId, region }),
    tags,
  });

  const role = (resourceName: string, name: string, description: string) =>
    new aws.iam.Role(resourceName, {
      name,
      path: ROLE_PATH,
      description,
      assumeRolePolicy: ecsTaskTrust(accountId),
      permissionsBoundary: boundary.arn,
      maxSessionDuration: 3600,
      tags,
    });

  // The service's tasks: its only access is `grantTaskAccess`.
  const taskRole = role(
    'connector-task-role',
    names.task,
    'connector-service tasks: the vault key, provider secrets, audit log'
  );
  // The one-off `connector_service migrate` task. Its database URL comes from
  // Doppler through the execution role; it needs no AWS API, so no policy.
  const migrationRole = role(
    'connector-migration-role',
    names.migration,
    'connector-service migrations: no AWS access'
  );
  // ECS itself, starting tasks: pulls the image, writes the container log,
  // reads APP_SECRETS_JSON (and the Grafana ingest token where the telemetry
  // sidecars send to Grafana), as DopplerEcsEnvironment's role does.
  const executionRole = role(
    'connector-execution-role',
    names.execution,
    'connector-service task execution: image, logs, Doppler config'
  );
  new aws.iam.RolePolicyAttachment('connector-execution-managed', {
    role: executionRole.name,
    policyArn:
      'arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy',
  });
  new aws.iam.RolePolicy('connector-execution-secrets', {
    role: executionRole.name,
    name: 'app-secrets',
    policy: pulumi.jsonStringify({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Action: 'secretsmanager:GetSecretValue',
          Resource: grafanaIngestSecretArn
            ? [args.dopplerSyncSecretArn, grafanaIngestSecretArn]
            : [args.dopplerSyncSecretArn],
        },
      ],
    }),
  });

  return {
    taskRole,
    executionRole,
    migrationRole,
    boundaryPolicyArn: boundary.arn,
  };
}

/** The task role's own policy, as a document (tests read it). */
export function taskAccessDocument(args: {
  vaultKeyArn: pulumi.Input<string>;
  tokenKeyArn: pulumi.Input<string>;
  secretsKeyArn: pulumi.Input<string>;
  secretArns: pulumi.Input<string>[];
  auditLogGroupArn: pulumi.Input<string>;
  region: string;
}) {
  return pulumi.jsonStringify({
    Version: '2012-10-17',
    Statement: [
      {
        // Envelope encryption of credentials, only under the vault's context.
        Sid: 'SealAndOpenCredentials',
        Effect: 'Allow',
        Action: ['kms:Decrypt', 'kms:GenerateDataKey'],
        Resource: args.vaultKeyArn,
        Condition: {
          StringEquals: {
            [`kms:EncryptionContext:${VAULT_CONTEXT.purposeKey}`]:
              VAULT_CONTEXT.purpose,
          },
        },
      },
      {
        Sid: 'ReadTokenPublicKey',
        Effect: 'Allow',
        Action: ['kms:GetPublicKey', 'kms:DescribeKey'],
        Resource: args.tokenKeyArn,
      },
      {
        Sid: 'ReadProviderSecrets',
        Effect: 'Allow',
        Action: ['secretsmanager:GetSecretValue'],
        Resource: args.secretArns,
      },
      {
        Sid: 'DecryptProviderSecrets',
        Effect: 'Allow',
        Action: ['kms:Decrypt'],
        Resource: args.secretsKeyArn,
        Condition: {
          StringEquals: {
            'kms:ViaService': `secretsmanager.${args.region}.amazonaws.com`,
          },
        },
      },
      {
        // FireLens' cloudwatch_logs output runs with the task role.
        Sid: 'WriteAuditLog',
        Effect: 'Allow',
        Action: [
          'logs:CreateLogStream',
          'logs:DescribeLogStreams',
          'logs:PutLogEvents',
        ],
        Resource: [
          args.auditLogGroupArn,
          pulumi.interpolate`${args.auditLogGroupArn}:*`,
        ],
      },
    ],
  });
}

export function grantTaskAccess(args: {
  tags: Record<string, string>;
  taskRole: aws.iam.Role;
  vaultKeyArn: pulumi.Input<string>;
  tokenKeyArn: pulumi.Input<string>;
  secretsKeyArn: pulumi.Input<string>;
  secretArns: pulumi.Output<string>[];
  auditLogGroupArn: pulumi.Input<string>;
}): void {
  new aws.iam.RolePolicy('connector-task-access', {
    role: args.taskRole.name,
    name: 'connector-access',
    policy: taskAccessDocument({
      ...args,
      region: aws.config.requireRegion(),
    }),
  });
}
