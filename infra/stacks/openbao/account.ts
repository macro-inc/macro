// The OpenBao AWS account and the one provider every stack file uses for it.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { stack } from '../../packages/shared';

/** `macro-openbao`, the account that holds dev and prod OpenBao. */
export const OPENBAO_ACCOUNT_ID = '169344408001';

/**
 * This environment's deploy role (the account bootstrap's
 * `openbao-deploy-<env>`). Only the stack's key policies name it, as their
 * administrator; how Pulumi authenticates doesn't depend on it.
 */
export const DEPLOY_ROLE_ARN = new pulumi.Config().require('deployRoleArn');

/**
 * The AWS profile with the OpenBao account's credentials. `deploy-openbao.yml`
 * writes it from its own GitHub OIDC session in that account: the deploy role
 * for `up`, the read-only preview role for a preview. Nothing in the main
 * account can assume into the OpenBao account. The default provider uses the
 * `main` profile the same workflow writes.
 */
export const OPENBAO_PROFILE = 'openbao';

export const openbaoAccount = new aws.Provider(`openbao-account-${stack}`, {
  region: aws.config.requireRegion(),
  allowedAccountIds: [OPENBAO_ACCOUNT_ID],
  profile: OPENBAO_PROFILE,
  defaultTags: { tags: { 'openbao:env': stack } },
});
