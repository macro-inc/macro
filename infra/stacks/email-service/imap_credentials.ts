import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';

const CREDENTIAL_KMS_ACTIONS = ['kms:Encrypt', 'kms:Decrypt'];
// Matches the purpose in crates/email/imap_engine/outbound/src/crypto.rs. The key
// refuses any call that does not carry it, so even its own role cannot use it
// as a general-purpose encryption oracle.
const CREDENTIAL_KMS_PURPOSE = 'imap-credentials-v1';

type ImapCredentialKeyArgs = {
  // The task role of every process that runs the IMAP engine.
  role: aws.iam.Role;
  deletionWindowInDays: number;
  tags: { [key: string]: string };
};

/**
 * KMS key for saved IMAP/SMTP mailbox passwords. The engine runs inside the
 * email service and its pubsub workers, so their task role is the only
 * principal that may encrypt or decrypt with it.
 */
export class ImapCredentialKey extends pulumi.ComponentResource {
  readonly keyArn: pulumi.Output<string>;
  readonly alias: pulumi.Output<string>;

  constructor(
    name: string,
    args: ImapCredentialKeyArgs,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('my:components:ImapCredentialKey', name, {}, opts);
    const { role, tags } = args;
    const child = { parent: this };
    const accountRootArn = pulumi.interpolate`arn:aws:iam::${aws.getCallerIdentityOutput().accountId}:root`;
    const key = new aws.kms.Key(
      `${name}-key`,
      {
        description: `IMAP/SMTP mailbox credentials for ${stack}`,
        deletionWindowInDays: args.deletionWindowInDays,
        enableKeyRotation: true,
        policy: aws.iam.getPolicyDocumentOutput({
          statements: [
            {
              sid: 'AllowAccountKeyAdministration',
              effect: 'Allow',
              principals: [{ type: 'AWS', identifiers: [accountRootArn] }],
              actions: [
                'kms:CancelKeyDeletion',
                'kms:Create*',
                'kms:Delete*',
                'kms:Describe*',
                'kms:Disable*',
                'kms:Enable*',
                'kms:Get*',
                'kms:List*',
                'kms:Put*',
                'kms:Revoke*',
                'kms:ScheduleKeyDeletion',
                'kms:TagResource',
                'kms:UntagResource',
                'kms:Update*',
              ],
              resources: ['*'],
            },
            {
              sid: 'AllowEmailServiceCredentialEncryption',
              effect: 'Allow',
              principals: [{ type: 'AWS', identifiers: [role.arn] }],
              actions: CREDENTIAL_KMS_ACTIONS,
              resources: ['*'],
              conditions: [
                {
                  test: 'StringEquals',
                  variable: 'kms:EncryptionContext:purpose',
                  values: [CREDENTIAL_KMS_PURPOSE],
                },
              ],
            },
          ],
        }).json,
        tags,
      },
      { parent: this, protect: stack === 'prod' }
    );
    const alias = new aws.kms.Alias(
      `${name}-key-alias`,
      {
        name: `alias/imap-credentials-${stack}`,
        targetKeyId: key.keyId,
      },
      child
    );
    new aws.iam.RolePolicy(
      `${name}-kms-policy`,
      {
        role: role.id,
        policy: {
          Version: '2012-10-17',
          Statement: [
            {
              Action: CREDENTIAL_KMS_ACTIONS,
              Resource: key.arn,
              Effect: 'Allow',
              Condition: {
                StringEquals: {
                  'kms:EncryptionContext:purpose': CREDENTIAL_KMS_PURPOSE,
                },
              },
            },
          ],
        },
      },
      child
    );
    this.keyArn = key.arn;
    this.alias = alias.name;
    this.registerOutputs({ keyArn: this.keyArn, alias: this.alias });
  }
}
