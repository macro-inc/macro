import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { config, stack } from '../../packages/shared';
import { get_coparse_api_vpc } from '../../packages/vpc';
import {
  EmailSuppressionLambda,
  type EmailSuppressionLambdaEnvVars,
} from './email-suppression';

// The SES identity notification emails are sent from
// (`crates/email/email_utils/src/macro_sender.rs`).
const MACRO_NOTIFICATION_SENDER_DOMAIN = 'notification.macro.com';

let emailSuppression: EmailSuppressionLambda | undefined;
if (stack === 'prod') {
  const tags = {
    environment: stack,
    tech_lead: 'teo',
    project: 'email-suppression',
  };

  const DATABASE_URL = aws.secretsmanager
    .getSecretVersionOutput({
      secretId: config.require(`macro_db_proxy_secret_key`),
    })
    .apply((secret) => secret.secretString);

  const bouncArn = config.require('bounc_arn');
  const complaintArn = config.require('complaint_arn');

  const coparse_api_vpc = get_coparse_api_vpc();

  const emailSuppressionEnvVars: EmailSuppressionLambdaEnvVars = {
    DATABASE_URL: pulumi.interpolate`${DATABASE_URL}`,
    ENVIRONMENT: stack,
    RUST_LOG: 'email_suppression_handler=trace,macro_http_request=info',
  };

  emailSuppression = new EmailSuppressionLambda(`email-suppression-${stack}`, {
    envVars: emailSuppressionEnvVars,
    vpc: coparse_api_vpc,
    tags,
  });

  // Add these lines after creating your emailSuppression Lambda
  new aws.sns.TopicSubscription(`bounce-subscription-${stack}`, {
    topic: bouncArn,
    protocol: 'lambda',
    endpoint: emailSuppression.lambda.arn,
  });

  new aws.sns.TopicSubscription(`complaint-subscription-${stack}`, {
    topic: complaintArn,
    protocol: 'lambda',
    endpoint: emailSuppression.lambda.arn,
  });

  new aws.lambda.Permission(`bounce-permission-${stack}`, {
    function: emailSuppression.lambda.name,
    action: 'lambda:InvokeFunction',
    principal: 'sns.amazonaws.com',
    sourceArn: bouncArn,
  });

  new aws.lambda.Permission(`complaint-permission-${stack}`, {
    function: emailSuppression.lambda.name,
    action: 'lambda:InvokeFunction',
    principal: 'sns.amazonaws.com',
    sourceArn: complaintArn,
  });

  // Notification emails go out from their own SES identity. Without these its
  // bounces and complaints never reach the suppression Lambda. Dev sends from
  // the same identity, so its feedback lands here too. The full original
  // headers stay out (SES still sends the common ones). The identity's email
  // feedback forwarding is not managed here and stays as it is.
  const notificationIdentityTopics = {
    Bounce: bouncArn,
    Complaint: complaintArn,
  };
  for (const [notificationType, topicArn] of Object.entries(
    notificationIdentityTopics
  )) {
    new aws.ses.IdentityNotificationTopic(
      `notification-identity-${notificationType.toLowerCase()}-topic-${stack}`,
      {
        identity: MACRO_NOTIFICATION_SENDER_DOMAIN,
        notificationType,
        topicArn,
        includeOriginalHeaders: false,
      }
    );
  }
}

export const emailSuppressionLambdaRoleArn = emailSuppression?.role.arn;
export const emailSuppressionLambdaName = emailSuppression?.lambda.name;
export const emailSuppressionLambdaId = emailSuppression?.lambda.id;
export const emailSuppressionLambdaArn = emailSuppression?.lambda.arn;
