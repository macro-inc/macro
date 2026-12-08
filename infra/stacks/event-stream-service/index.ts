import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { config, getMacroApiToken, stack } from '../../packages/shared';
import { get_coparse_api_vpc } from '../../packages/vpc';
import { EventStreamService } from './service';

const tags = {
  environment: stack,
  tech_lead: 'teo',
  project: 'event-stream-service',
};

export const coparse_api_vpc = get_coparse_api_vpc();

const JWT_SECRET_KEY = config.require('jwt_secret_key');
const jwtSecretKeyArn: pulumi.Output<string> = aws.secretsmanager
  .getSecretVersionOutput({ secretId: JWT_SECRET_KEY })
  .apply((secret) => secret.arn);

const MACRO_API_TOKENS = getMacroApiToken();

const cloudStorageStack = new pulumi.StackReference('cloud-storage-stack', {
  name: `macro-inc/document-storage/${stack}`,
});

const cloudStorageClusterArn: pulumi.Output<string> = cloudStorageStack
  .getOutput('cloudStorageClusterArn')
  .apply((arn) => arn as string);

const cloudStorageClusterName: pulumi.Output<string> = cloudStorageStack
  .getOutput('cloudStorageClusterName')
  .apply((name) => name as string);

// Webhook ingestion queues deliveries on the document storage service's
// webhook event queue; that service's worker sends them.
const cloudStorageServiceStack = new pulumi.StackReference(
  'cloud-storage-service-stack',
  { name: `macro-inc/cloud-storage-service/${stack}` }
);

const webhookEventQueueArn: pulumi.Output<string> = cloudStorageServiceStack
  .getOutput('webhookEventQueueArn')
  .apply((arn) => arn as string);

const containerEnvVars = [
  { name: 'ENVIRONMENT', value: stack },
  { name: 'DD_SERVICE', value: 'event-stream-service' },
  { name: 'DD_ENV', value: stack },
];

new EventStreamService('event-stream-service', {
  webhookEventQueueArn,
  vpc: coparse_api_vpc,
  tags,
  containerEnvVars,
  platform: { family: 'linux', architecture: 'amd64' },
  serviceContainerPort: 8080,
  healthCheckPath: '/health',
  ecsClusterArn: cloudStorageClusterArn,
  cloudStorageClusterName,
  secretKeyArns: [jwtSecretKeyArn, MACRO_API_TOKENS.macroApiTokenPublicKeyArn],
});
