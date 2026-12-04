import * as aws from '@pulumi/aws';

// Read only metadata: ECS and Lambda extensions retrieve the value at runtime.
export const DATADOG_API_KEY_SECRET_ARN = aws.secretsmanager.getSecretOutput({
  name: 'datadog-api-key',
}).arn;
