// Doppler is the service's only config source in ECS (APP_SECRETS_JSON). The
// values infrastructure makes are written here; everything else in the
// project is set by hand. Stable URLs are typed in `service_urls`, never here.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import * as doppler from '@pulumiverse/doppler';
import { stack } from '../../packages/shared';

export const DOPPLER_PROJECT = 'connector-service';
/** The private API (behind the NLB) and the public pages (behind the ALB). */
export const PRIVATE_PORT = 8080;
export const PUBLIC_PORT = 8081;

/** Doppler's config slug for a stack. */
export function dopplerConfig(stackName: string): string {
  return stackName === 'prod' ? 'prd' : stackName;
}

/** What Macro's signers put in `aud`: the connector of this environment only. */
export function tokenAudience(stackName: string): string {
  return `connector-service-${stackName}`;
}

/** Where Doppler syncs the config (`infra/stacks/doppler-projects`). */
export function dopplerSyncSecretName(stackName: string): string {
  return `/doppler-sync/${DOPPLER_PROJECT}/${stackName}/doppler`;
}

export function dopplerSync(): {
  syncSecretArn: pulumi.Output<string>;
  containerSecrets: { name: string; valueFrom: pulumi.Input<string> }[];
} {
  // The ARN only: never the value into Pulumi state.
  const syncSecretArn = aws.secretsmanager.getSecretOutput({
    name: dopplerSyncSecretName(stack),
  }).arn;
  return {
    syncSecretArn,
    containerSecrets: [{ name: 'APP_SECRETS_JSON', valueFrom: syncSecretArn }],
  };
}

/** Every value the stack writes, by Doppler key (tests read it). */
export function dopplerValues(args: {
  stackName: string;
  databaseUrl: pulumi.Input<string>;
  vaultKeyArn: pulumi.Input<string>;
  tokenPublicKeys: pulumi.Input<{ kid: string; pem: string }[]>;
  secretArns: pulumi.Input<string>[];
  tokenIssuer: string;
}): Record<string, pulumi.Input<string>> {
  return {
    ENVIRONMENT: args.stackName,
    PORT: String(PRIVATE_PORT),
    PUBLIC_PORT: String(PUBLIC_PORT),
    CONNECTOR_DATABASE_URL: args.databaseUrl,
    CONNECTOR_KMS_KEY_ID: args.vaultKeyArn,
    CONNECTOR_SECRET_IDS: pulumi.jsonStringify(args.secretArns),
    CONNECTOR_TOKEN_PUBLIC_KEYS: pulumi.jsonStringify(args.tokenPublicKeys),
    CONNECTOR_TOKEN_AUDIENCE: tokenAudience(args.stackName),
    CONNECTOR_TOKEN_ISSUER: args.tokenIssuer,
  };
}

export function writeDopplerConfig(args: {
  databaseUrl: pulumi.Output<string>;
  vaultKeyArn: pulumi.Input<string>;
  tokenPublicKeys: pulumi.Output<{ kid: string; pem: string }[]>;
  secretArns: pulumi.Output<string>[];
  tokenIssuer: string;
}): { ready: pulumi.Resource[] } {
  const config = dopplerConfig(stack);
  const ready = Object.entries(
    dopplerValues({ ...args, stackName: stack })
  ).map(
    ([name, value]) =>
      new doppler.Secret(`connector-doppler-${name}`, {
        project: DOPPLER_PROJECT,
        config,
        name,
        value,
      })
  );
  return { ready };
}
