// Doppler is the service's only config source in ECS (APP_SECRETS_JSON). The
// values infrastructure makes are written here; everything else in the
// project is set by hand. Stable URLs are typed in `service_urls`, never here.
//
// The stack is also the single source of what Macro's two callers need from
// it: the token key's ID (both) and the events signing secret (the harness),
// written into their Doppler projects next to the connector's own.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import * as random from '@pulumi/random';
import * as doppler from '@pulumiverse/doppler';
import { stack } from '../../packages/shared';
import { PRIVATE_PORT, PUBLIC_PORT } from './constants';
import type { TokenPublicKey } from './settings';

export const DOPPLER_PROJECT = 'connector-service';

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
  tokenPublicKeys: pulumi.Input<TokenPublicKey[]>;
  /** Dev's test keys (`connector-service:extraTokenPublicKeys`), after the KMS key. */
  extraTokenPublicKeys: TokenPublicKey[];
  secretArns: pulumi.Input<string>[];
  tokenIssuer: string;
  eventsSigningSecret: pulumi.Input<string>;
}): Record<string, pulumi.Input<string>> {
  return {
    ENVIRONMENT: args.stackName,
    PORT: String(PRIVATE_PORT),
    PUBLIC_PORT: String(PUBLIC_PORT),
    CONNECTOR_DATABASE_URL: args.databaseUrl,
    CONNECTOR_KMS_KEY_ID: args.vaultKeyArn,
    CONNECTOR_SECRET_IDS: pulumi.jsonStringify(args.secretArns),
    CONNECTOR_TOKEN_PUBLIC_KEYS: pulumi.jsonStringify(
      pulumi
        .output(args.tokenPublicKeys)
        .apply((keys) => [...keys, ...args.extraTokenPublicKeys])
    ),
    CONNECTOR_TOKEN_AUDIENCE: tokenAudience(args.stackName),
    CONNECTOR_TOKEN_ISSUER: args.tokenIssuer,
    CONNECTOR_EVENTS_SIGNING_SECRET: args.eventsSigningSecret,
  };
}

/**
 * What the stack writes into its callers' Doppler projects (same config
 * slug), by project and key. Both sign connector tokens with the KMS token
 * key, named by its bare key ID (the `kid` in CONNECTOR_TOKEN_PUBLIC_KEYS, not
 * the ARN or alias); the harness also verifies the events the connector
 * posts to it. Their MACRO_API_TOKEN_ISSUER (the tokens' `iss`) is theirs,
 * already set by hand, and equals `connector-service:tokenIssuer`.
 */
export function callerDopplerValues(args: {
  tokenKeyId: pulumi.Input<string>;
  eventsSigningSecret: pulumi.Input<string>;
}): Record<string, Record<string, pulumi.Input<string>>> {
  return {
    'agent-harness-service': {
      CONNECTOR_TOKEN_KMS_KEY_ID: args.tokenKeyId,
      CONNECTOR_EVENTS_SIGNING_SECRET: args.eventsSigningSecret,
    },
    // Document storage service's project.
    'cloud-storage-service': {
      CONNECTOR_TOKEN_KMS_KEY_ID: args.tokenKeyId,
    },
  };
}

/**
 * Every Doppler secret the stack writes, by project and key: its own, and its
 * callers' unless `writeCallerConfig` is off (dev's additive deploy, where the
 * callers keep the values they have).
 */
export function dopplerSecrets(args: {
  stackName: string;
  databaseUrl: pulumi.Input<string>;
  vaultKeyArn: pulumi.Input<string>;
  tokenKeyId: pulumi.Input<string>;
  tokenPublicKeys: pulumi.Input<TokenPublicKey[]>;
  extraTokenPublicKeys: TokenPublicKey[];
  secretArns: pulumi.Input<string>[];
  tokenIssuer: string;
  eventsSigningSecret: pulumi.Input<string>;
  writeCallerConfig: boolean;
}): {
  resourceName: string;
  project: string;
  name: string;
  value: pulumi.Input<string>;
}[] {
  const own = Object.entries(dopplerValues(args)).map(([name, value]) => ({
    resourceName: `connector-doppler-${name}`,
    project: DOPPLER_PROJECT,
    name,
    value,
  }));
  const callers = args.writeCallerConfig
    ? Object.entries(callerDopplerValues(args)).flatMap(([project, values]) =>
        Object.entries(values).map(([name, value]) => ({
          resourceName: `connector-caller-doppler-${project}-${name}`,
          project,
          name,
          value,
        }))
      )
    : [];
  return [...own, ...callers];
}

export function writeDopplerConfig(args: {
  databaseUrl: pulumi.Output<string>;
  vaultKeyArn: pulumi.Input<string>;
  tokenKeyId: pulumi.Input<string>;
  tokenPublicKeys: pulumi.Output<TokenPublicKey[]>;
  extraTokenPublicKeys: TokenPublicKey[];
  secretArns: pulumi.Output<string>[];
  tokenIssuer: string;
  writeCallerConfig: boolean;
}): { ready: pulumi.Resource[] } {
  const config = dopplerConfig(stack);
  // The HMAC key the connector signs the events it posts to the harness
  // with. Generated once; kept in Pulumi state (encrypted) and Doppler only.
  // Replacing it changes both sides at once, but each picks it up only on its
  // next deploy, so deliveries fail in between: `protect`.
  const eventsSigningSecret = new random.RandomPassword(
    'connector-events-signing-secret',
    { length: 64, special: false },
    { protect: true }
  ).result;
  const ready: pulumi.Resource[] = [];
  for (const secret of dopplerSecrets({
    ...args,
    stackName: stack,
    eventsSigningSecret,
  })) {
    const resource = new doppler.Secret(secret.resourceName, {
      project: secret.project,
      config,
      name: secret.name,
      value: secret.value,
    });
    if (secret.project === DOPPLER_PROJECT) {
      ready.push(resource);
    }
  }
  return { ready };
}
