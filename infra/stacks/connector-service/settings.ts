import { createPublicKey } from 'node:crypto';
import * as pulumi from '@pulumi/pulumi';

/** A verification key the connector trusts besides the KMS token key. */
export type TokenPublicKey = { kid: string; pem: string };

/**
 * The stack's data: the only values dev and prod may differ in. Sizes,
 * counts, retention and protections are constants in code, never config.
 */
export type Settings = {
  /** `10.x` of `connector-service:vpcCidr`, a `10.x.0.0/16`. */
  cidrPrefix: string;
  /**
   * The OAuth identity hosts, the primary origin's first; the public
   * certificate covers them, validated by records the stack doesn't own. The
   * stack makes no record of any kind for them.
   */
  publicHostnames: string[];
  /** The PrivateLink name Macro's services call. */
  privateHostname: string;
  /** The `iss` of the Macro-minted tokens the service accepts. */
  tokenIssuer: string;
  /**
   * Dev only: the host the public edge is served on while the identity hosts
   * stay elsewhere. The stack adds it to the certificate, makes its
   * validation record and points it at the ALB.
   */
  servedHostname?: string;
  /** Dev only: an SSM box's group (shared VPC) the consumer endpoint admits. */
  tunnelSecurityGroupName?: string;
  /** Dev only: a private-certificate name that resolves to 127.0.0.1. */
  tunnelHostname?: string;
  /** Dev only: test verification keys after the KMS key, `devtest-` kids. */
  extraTokenPublicKeys: TokenPublicKey[];
  /** Whether the stack writes its callers' Doppler values (default true). */
  writeCallerConfig: boolean;
};

/** Keys a prod stack must not set: each exists for the additive dev deploy. */
export const DEV_ONLY_KEYS = [
  'servedHostname',
  'tunnelSecurityGroupName',
  'tunnelHostname',
  'extraTokenPublicKeys',
  'writeCallerConfig',
] as const;

/** The raw `connector-service:*` config, as Pulumi hands it over. */
export type RawSettings = {
  vpcCidr: string;
  publicHostnames: unknown;
  privateHostname: string;
  tokenIssuer: string;
} & Partial<Record<(typeof DEV_ONLY_KEYS)[number], unknown>>;

export function readSettings(): Settings {
  const config = new pulumi.Config('connector-service');
  return parseSettings(
    {
      vpcCidr: config.require('vpcCidr'),
      publicHostnames: config.requireObject<unknown>('publicHostnames'),
      privateHostname: config.require('privateHostname'),
      tokenIssuer: config.require('tokenIssuer'),
      servedHostname: config.get('servedHostname'),
      tunnelSecurityGroupName: config.get('tunnelSecurityGroupName'),
      tunnelHostname: config.get('tunnelHostname'),
      extraTokenPublicKeys: config.getObject<unknown>('extraTokenPublicKeys'),
      writeCallerConfig: config.getObject<unknown>('writeCallerConfig'),
    },
    pulumi.getStack()
  );
}

/**
 * Validates the raw config; only the `dev` stack may set DEV_ONLY_KEYS (any
 * other stack name, prod or a new one, fails closed).
 */
export function parseSettings(raw: RawSettings, stackName: string): Settings {
  if (stackName !== 'dev') {
    for (const key of DEV_ONLY_KEYS) {
      if (raw[key] !== undefined) {
        throw new Error(
          `connector-service:${key} is dev only and must not be set on ${stackName}`
        );
      }
    }
  }
  const publicHostnames = parsePublicHostnames(raw.publicHostnames);
  const servedHostname =
    raw.servedHostname === undefined
      ? undefined
      : parseHostname(
          raw.servedHostname,
          'macro.com',
          'connector-service:servedHostname'
        );
  if (servedHostname && publicHostnames.includes(servedHostname)) {
    throw new Error(
      'connector-service:servedHostname must not be one of publicHostnames (those are the identity hosts)'
    );
  }
  const writeCallerConfig = raw.writeCallerConfig ?? true;
  if (typeof writeCallerConfig !== 'boolean') {
    throw new Error('connector-service:writeCallerConfig must be a boolean');
  }
  const tunnelSecurityGroupName = raw.tunnelSecurityGroupName;
  if (
    tunnelSecurityGroupName !== undefined &&
    (typeof tunnelSecurityGroupName !== 'string' ||
      !/^[A-Za-z0-9._-]+$/.test(tunnelSecurityGroupName))
  ) {
    throw new Error(
      'connector-service:tunnelSecurityGroupName must be a security group name'
    );
  }
  return {
    cidrPrefix: parseVpcCidr(raw.vpcCidr),
    publicHostnames,
    privateHostname: parseHostname(
      raw.privateHostname,
      'macro-internal.com',
      'connector-service:privateHostname'
    ),
    tokenIssuer: raw.tokenIssuer,
    servedHostname,
    tunnelSecurityGroupName,
    tunnelHostname:
      raw.tunnelHostname === undefined
        ? undefined
        : parseHostname(
            raw.tunnelHostname,
            'macro-internal.com',
            'connector-service:tunnelHostname'
          ),
    extraTokenPublicKeys: parseExtraTokenPublicKeys(raw.extraTokenPublicKeys),
    writeCallerConfig,
  };
}

/** Takes a `10.x.0.0/16` other than the shared VPC's and returns `10.x`. */
export function parseVpcCidr(cidr: string): string {
  const match = /^10\.(\d{1,3})\.0\.0\/16$/.exec(cidr);
  const second = match ? Number(match[1]) : Number.NaN;
  if (!match || second < 1 || second > 255) {
    throw new Error(
      `connector-service:vpcCidr must be a 10.x.0.0/16 other than the shared VPC's 10.0.0.0/16, got ${cidr}`
    );
  }
  return `10.${second}`;
}

/** A non-empty list of distinct hosts under macro.com. */
export function parsePublicHostnames(value: unknown): string[] {
  if (!Array.isArray(value) || value.length === 0) {
    throw new Error(
      'connector-service:publicHostnames must be a non-empty list of hosts'
    );
  }
  const hosts = value.map((host) =>
    parseHostname(host, 'macro.com', 'connector-service:publicHostnames')
  );
  if (new Set(hosts).size !== hosts.length) {
    throw new Error('connector-service:publicHostnames lists a host twice');
  }
  return hosts;
}

const PUBLIC_KEY_PEM =
  /^-----BEGIN PUBLIC KEY-----\n[A-Za-z0-9+/=\n]+\n-----END PUBLIC KEY-----\n?$/;

/**
 * Test verification keys: distinct `devtest-` kids (the binary refuses them
 * outside dev), each a PEM public key (SPKI), never a private key.
 */
export function parseExtraTokenPublicKeys(value: unknown): TokenPublicKey[] {
  const key = 'connector-service:extraTokenPublicKeys';
  if (value === undefined) {
    return [];
  }
  if (!Array.isArray(value)) {
    throw new Error(`${key} must be a list of {kid, pem}`);
  }
  const keys = value.map((entry: unknown, index) => {
    const { kid, pem } = (entry ?? {}) as Record<string, unknown>;
    if (typeof kid !== 'string' || !/^devtest-[a-z0-9-]+$/.test(kid)) {
      throw new Error(`${key}[${index}]: kid must start with 'devtest-'`);
    }
    if (typeof pem !== 'string' || !PUBLIC_KEY_PEM.test(pem)) {
      throw new Error(`${key}[${index}]: pem must be a PEM public key`);
    }
    try {
      createPublicKey(pem);
    } catch {
      throw new Error(`${key}[${index}]: pem is not a readable public key`);
    }
    return { kid, pem };
  });
  if (new Set(keys.map((k) => k.kid)).size !== keys.length) {
    throw new Error(`${key} lists a kid twice`);
  }
  return keys;
}

function parseHostname(value: unknown, zone: string, key: string): string {
  if (
    typeof value !== 'string' ||
    !/^([a-z0-9]([a-z0-9-]*[a-z0-9])?\.)+[a-z]+$/.test(value) ||
    !value.endsWith(`.${zone}`)
  ) {
    throw new Error(
      `${key}: ${JSON.stringify(value)} is not a lowercase host in ${zone}`
    );
  }
  return value;
}
