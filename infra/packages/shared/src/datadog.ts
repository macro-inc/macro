import * as aws from '@pulumi/aws';

// Shared-only stacks must not need Datadog access merely to import this module.
export function getDatadogApiKeySecretArn() {
  return aws.secretsmanager.getSecretOutput({ name: 'datadog-api-key' }).arn;
}
