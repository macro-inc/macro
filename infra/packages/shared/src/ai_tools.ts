import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../shared';

/**
 * Infrastructure wiring required by services that host the `agent_tools` crate
 * (see `crates/ai/primitives/agent_tools/src/build_context.rs`). Callers spread
 * these into their service's IAM role and container environment alongside any
 * service-specific values.
 */
export type AiToolsInfra = {
  secretArns: pulumi.Output<string>[];
  queueArns: pulumi.Output<string>[];
  bucketArns: pulumi.Output<string>[];
};

/**
 * The key native MCP servers' credentials are encrypted with. A host of the
 * `connectors` crate reads it by name (`MCP_CREDENTIALS_KEY_SECRET_NAME`, see
 * `crates/ai/primitives/agent_tools/src/connectors_config.rs`) and needs read access to it.
 */
export function getMcpCredentialsKey(): {
  secretName: string;
  secretArn: pulumi.Output<string>;
} {
  const secretName = `mcp-credentials-key-${stack}`;
  const secretArn: pulumi.Output<string> = aws.secretsmanager
    .getSecretOutput({ name: secretName })
    .apply((s) => s.arn);
  return { secretName, secretArn };
}

/**
 * Returns the env vars, secret/queue/bucket ARNs needed by any service that
 * hosts `agent_tools::build_tool_service_context_from_env`. Stack references are
 * namespaced with `ai-tools-` so callers can keep their own references to the
 * same target stacks for unrelated outputs (e.g. cluster info).
 */
export function getAiToolsInfra(): AiToolsInfra {
  const cloudStorageStack = new pulumi.StackReference(
    'ai-tools-cloud-storage-stack',
    { name: `macro-inc/document-storage/${stack}` }
  );
  const cloudStorageServiceStack = new pulumi.StackReference(
    'ai-tools-cloud-storage-service-stack',
    { name: `macro-inc/cloud-storage-service/${stack}` }
  );
  const emailServiceStack = new pulumi.StackReference(
    'ai-tools-email-service-stack',
    { name: `macro-inc/email-service/${stack}` }
  );
  const notificationServiceStack = new pulumi.StackReference(
    'ai-tools-notification-service-stack',
    { name: `macro-inc/notification-service/${stack}` }
  );
  const searchEventQueueStack = new pulumi.StackReference(
    'ai-tools-search-event-queue-stack',
    { name: `macro-inc/search-event-queue/${stack}` }
  );
  const contactsServiceStack = new pulumi.StackReference(
    'ai-tools-contacts-service-stack',
    { name: `macro-inc/contacts-service/${stack}` }
  );

  const documentStorageBucketArn: pulumi.Output<string> = cloudStorageStack
    .getOutput('documentStorageBucketArn')
    .apply((v) => v as string);

  const docxUploadBucketArn: pulumi.Output<string> = cloudStorageServiceStack
    .getOutput('docxUploadBucketArn')
    .apply((v) => v as string);

  const documentDeleteQueueArn: pulumi.Output<string> = cloudStorageServiceStack
    .getOutput('deleteDocumentQueueArn')
    .apply((v) => v as string);

  // Queue names come from the `macro_queues` crate at runtime; we only need the
  // ARNs here for the IAM send/receive grants below.
  const emailScheduledQueueArn: pulumi.Output<string> = emailServiceStack
    .getOutput('scheduledQueueArn')
    .apply((v) => v as string);

  const gmailOpsQueueArn: pulumi.Output<string> = emailServiceStack
    .getOutput('gmailOpsQueueArn')
    .apply((v) => v as string);

  // `SendEmail` stages attachments in the email service's bucket; the hosts
  // read its name from `ATTACHMENT_BUCKET` and need write access to it. The
  // name is fixed by `stacks/email-service/attachments-bucket.ts`, so the ARN
  // is derived here rather than read from that stack's outputs, which keeps
  // these services deployable ahead of an email-service deploy.
  const emailAttachmentsBucketArn: pulumi.Output<string> = pulumi.output(
    `arn:aws:s3:::macro-email-attachments-${stack}`
  );

  const notificationIngressQueueArn: pulumi.Output<string> =
    notificationServiceStack
      .getOutput('notificationIngressQueueArn')
      .apply((v) => v as string);

  const searchEventQueueArn: pulumi.Output<string> = searchEventQueueStack
    .getOutput('searchEventQueueArn')
    .apply((v) => v as string);

  const contactsQueueArn: pulumi.Output<string> = contactsServiceStack
    .getOutput('contactsQueueArn')
    .apply((v) => v as string);

  const CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME = `linksharing-private-key-${stack}`;
  const cloudfrontPrivateKeySecretArn: pulumi.Output<string> =
    aws.secretsmanager
      .getSecretOutput({ name: CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME })
      .apply((s) => s.arn);

  const SYNC_SERVICE_AUTH_KEY_SECRET_NAME = `sync-service-key-${stack}`;
  const syncServiceAuthKeyArn: pulumi.Output<string> = aws.secretsmanager
    .getSecretVersionOutput({ secretId: SYNC_SERVICE_AUTH_KEY_SECRET_NAME })
    .apply((s) => s.arn);

  const mcpCredentialsKeyArn = getMcpCredentialsKey().secretArn;

  return {
    secretArns: [
      syncServiceAuthKeyArn,
      cloudfrontPrivateKeySecretArn,
      mcpCredentialsKeyArn,
    ],
    queueArns: [
      documentDeleteQueueArn,
      emailScheduledQueueArn,
      gmailOpsQueueArn,
      notificationIngressQueueArn,
      searchEventQueueArn,
      contactsQueueArn,
    ],
    bucketArns: [
      documentStorageBucketArn,
      docxUploadBucketArn,
      emailAttachmentsBucketArn,
    ],
  };
}

/**
 * Role ARNs of every service that hosts `agent_tools`. Resource-side policies
 * (e.g. the doc-storage bucket policy) use this to grant bulk access to the
 * group — adding a new tool-hosting service only requires updating this list.
 */
export function getAiToolsServiceRoleArns(): pulumi.Output<string>[] {
  const agentHarnessServiceStack = new pulumi.StackReference(
    'ai-tools-agent-harness-service-stack',
    { name: `macro-inc/agent-harness-service/${stack}` }
  );

  return [
    agentHarnessServiceStack
      .getOutput('agentHarnessServiceRoleArn')
      .apply((v) => v as string),
  ];
}
