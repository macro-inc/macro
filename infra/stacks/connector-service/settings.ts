import * as pulumi from '@pulumi/pulumi';

/**
 * The stack's data: the only values dev and prod may differ in. Sizes,
 * counts, retention and protections are constants in code, never config.
 */
export type Settings = {
  /** `10.x` of `connector-service:vpcCidr`, a `10.x.0.0/16`. */
  cidrPrefix: string;
  /** Public hosts, the primary origin's first; one certificate covers all. */
  publicHostnames: string[];
  /** The PrivateLink name Macro's services call. */
  privateHostname: string;
  /** The `iss` of the Macro-minted tokens the service accepts. */
  tokenIssuer: string;
};

export function readSettings(): Settings {
  const config = new pulumi.Config('connector-service');
  return {
    cidrPrefix: parseVpcCidr(config.require('vpcCidr')),
    publicHostnames: parsePublicHostnames(
      config.requireObject<unknown>('publicHostnames')
    ),
    privateHostname: parseHostname(
      config.require('privateHostname'),
      'macro-internal.com',
      'connector-service:privateHostname'
    ),
    tokenIssuer: config.require('tokenIssuer'),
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
