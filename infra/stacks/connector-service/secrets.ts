// Vendor OAuth client secrets, kept out of the shared Doppler workspace: one
// Secrets Manager secret per provider that needs its own OAuth client, and one
// for the service's own section (sealer keys, webhook signing key). The stack
// creates them empty; their values are filled out of band and never pass
// through Pulumi. Each holds one fragment of the binary's secrets JSON
// (`connector_outbound::secrets`); CONNECTOR_SECRET_IDS lists them all.
import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';
import { keyAdministrators } from './iam';

/**
 * The providers whose definitions need their own OAuth client: the
 * `providers` of services/connector_service/secrets.example.json, which the
 * binary's catalog check keeps complete (`secrets.test.ts` holds this list to
 * it). A provider added there needs a secret here before it can connect.
 */
export const PROVIDER_SECRET_IDS = [
  'dropbox-mcp',
  'github-mcp',
  'google-analytics-mcp',
  'google-bigquery-mcp',
  'google-calendar-mcp',
  'google-chat-mcp',
  'google-classroom-mcp',
  'google-docs-mcp',
  'google-drive',
  'google-forms',
  'google-mail-mcp',
  'google-meet',
  'google-search-console-mcp',
  'google-sheet-mcp',
  'google-slides-mcp',
  'google-tasks',
  'hubspot-mcp',
  'jira',
  'linear',
  'meta-mcp',
  'notion',
  'pipedrive-mcp',
  'slack',
  'youtube',
] as const;

/** Days a deleted secret can still be restored. */
export const RECOVERY_WINDOW_DAYS = 30;

export function providerSecretName(stackName: string, provider: string) {
  return `connector/${stackName}/provider/${provider}`;
}

/** The `service` section's secret. */
export function serviceSecretName(stackName: string) {
  return `connector/${stackName}/service`;
}

/** Only the readers and break-glass may read a value, whatever IAM allows. */
export function secretPolicy(args: {
  readerRoleArns: pulumi.Input<string>[];
  breakGlassRolePattern: pulumi.Input<string>;
}) {
  return aws.iam.getPolicyDocumentOutput({
    statements: [
      {
        sid: 'AllowConnectorRead',
        effect: 'Allow',
        principals: [{ type: 'AWS', identifiers: args.readerRoleArns }],
        actions: ['secretsmanager:GetSecretValue'],
        resources: ['*'],
      },
      {
        sid: 'DenyReadToOthers',
        effect: 'Deny',
        principals: [{ type: 'AWS', identifiers: ['*'] }],
        actions: ['secretsmanager:GetSecretValue'],
        resources: ['*'],
        conditions: [
          {
            test: 'ArnNotLike',
            variable: 'aws:PrincipalArn',
            values: [...args.readerRoleArns, args.breakGlassRolePattern],
          },
        ],
      },
    ],
  }).json;
}

export function createProviderSecrets(args: {
  tags: Record<string, string>;
  kmsKeyArn: pulumi.Input<string>;
  readerRoleArns: pulumi.Input<string>[];
}): { secretArns: pulumi.Output<string>[] } {
  const { tags } = args;
  const policy = secretPolicy({
    readerRoleArns: args.readerRoleArns,
    breakGlassRolePattern: keyAdministrators().breakGlassRolePattern,
  });

  const secret = (resourceName: string, name: string, description: string) => {
    // No SecretVersion: the value never enters Pulumi.
    const created = new aws.secretsmanager.Secret(
      resourceName,
      {
        name,
        description,
        kmsKeyId: args.kmsKeyArn,
        recoveryWindowInDays: RECOVERY_WINDOW_DAYS,
        tags,
      },
      { protect: true }
    );
    new aws.secretsmanager.SecretPolicy(`${resourceName}-policy`, {
      secretArn: created.arn,
      policy,
      blockPublicPolicy: true,
    });
    return created.arn;
  };

  const serviceSecret = secret(
    'connector-service-secret',
    serviceSecretName(stack),
    'connector-service: the service section (sealer keys, webhook signing key)'
  );
  const providerSecrets = PROVIDER_SECRET_IDS.map((provider) =>
    secret(
      `connector-provider-${provider}`,
      providerSecretName(stack, provider),
      `connector-service: OAuth clients of ${provider}`
    )
  );
  return { secretArns: [serviceSecret, ...providerSecrets] };
}
