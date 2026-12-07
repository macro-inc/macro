// STUB (part A's scaffold): owned by part B, which replaces it.
import type * as pulumi from '@pulumi/pulumi';

export function dopplerSync(): {
  syncSecretArn: pulumi.Output<string>;
  containerSecrets: { name: string; valueFrom: pulumi.Input<string> }[];
} {
  throw new Error('doppler.ts: not written yet');
}

export function writeDopplerConfig(_args: {
  databaseUrl: pulumi.Output<string>;
  vaultKeyArn: pulumi.Input<string>;
  tokenPublicKeys: pulumi.Output<{ kid: string; pem: string }[]>;
  secretArns: pulumi.Output<string>[];
  tokenIssuer: string;
}): { ready: pulumi.Resource[] } {
  throw new Error('doppler.ts: not written yet');
}
