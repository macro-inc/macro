import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { parsePublicHostnames, parseVpcCidr } from './settings';

/** Top-level `config:` keys of a stack file, and their values as text. */
function stackConfig(stackName: string): Map<string, string> {
  const text = readFileSync(
    join(__dirname, `Pulumi.${stackName}.yaml`),
    'utf8'
  );
  const entries = new Map<string, string>();
  let key: string | undefined;
  for (const line of text.split('\n')) {
    const top = /^ {2}([a-z-]+:[A-Za-z]+):\s*(.*)$/.exec(line);
    if (top) {
      key = top[1];
      entries.set(key, top[2]);
    } else if (key && /^ {4}- /.test(line)) {
      entries.set(key, `${entries.get(key)} ${line.trim()}`.trim());
    }
  }
  return entries;
}

describe('stack config', () => {
  const dev = stackConfig('dev');
  const prod = stackConfig('prod');

  test('dev and prod set the same keys: they differ only in data', () => {
    expect([...dev.keys()].sort()).toEqual([...prod.keys()].sort());
    expect(dev.size).toBeGreaterThan(0);
  });

  test('carries only data, never sizes, counts or protections', () => {
    expect([...dev.keys()].sort()).toEqual([
      'aws:allowedAccountIds',
      'aws:region',
      'connector-service:deployPrincipalArn',
      'connector-service:privateHostname',
      'connector-service:publicHostnames',
      'connector-service:tokenIssuer',
      'connector-service:vpcCidr',
    ]);
  });

  test('the two VPCs never overlap', () => {
    const devCidr = parseVpcCidr(dev.get('connector-service:vpcCidr') ?? '');
    const prodCidr = parseVpcCidr(prod.get('connector-service:vpcCidr') ?? '');
    expect(devCidr).not.toBe(prodCidr);
  });
});

/** A `service_url!` struct's URL for an environment, read from the Rust table. */
function serviceUrl(struct: string, env: 'dev' | 'prod'): string {
  const table = readFileSync(
    join(
      __dirname,
      '../../../crates/platform/config/service_urls/src/endpoints.rs'
    ),
    'utf8'
  );
  const body = new RegExp(`pub struct ${struct} \\{([^}]*)\\}`).exec(table);
  const url = body && new RegExp(`\\b${env}: "([^"]+)"`).exec(body[1]);
  if (!url) {
    throw new Error(`no ${env} URL for ${struct} in endpoints.rs`);
  }
  return url[1];
}

/** `publicHostnames` of a stack file, in order. */
function publicHosts(stackName: string): string[] {
  return parsePublicHostnames(
    (stackConfig(stackName).get('connector-service:publicHostnames') ?? '')
      .split(' ')
      .filter((word) => word !== '-')
  );
}

describe('public hostnames are the service origins', () => {
  // The binary's OAuth identity (redirect_uri, CIMD client IDs, hosted links)
  // is on these origins: the certificate must cover them, primary first.
  for (const env of ['dev', 'prod'] as const) {
    test(`${env}: ConnectorPublicUrl first, then the legacy and hosted hosts`, () => {
      const host = (struct: string) => new URL(serviceUrl(struct, env)).host;
      const primary = host('ConnectorPublicUrl');
      const expected = [
        ...new Set([
          primary,
          host('ConnectorLegacyPublicUrl'),
          host('ConnectorHostedUrl'),
        ]),
      ];
      expect(publicHosts(env)).toEqual(expected);
    });
  }

  test('pins the origins themselves', () => {
    expect(publicHosts('dev')).toEqual([
      'connect.dev.macro.com',
      'connect-dev.macro.com',
    ]);
    expect(publicHosts('prod')).toEqual(['connect.macro.com']);
  });
});

describe('settings', () => {
  test('takes a 10.x.0.0/16 other than the shared VPC', () => {
    expect(parseVpcCidr('10.42.0.0/16')).toBe('10.42');
    for (const cidr of [
      '10.0.0.0/16',
      '10.42.0.0/20',
      '10.42.1.0/16',
      '192.168.0.0/16',
      '10.256.0.0/16',
    ]) {
      expect(() => parseVpcCidr(cidr)).toThrow('connector-service:vpcCidr');
    }
  });

  test('takes any non-empty list of distinct macro.com hosts', () => {
    expect(
      parsePublicHostnames([
        'connector.dev.macro.com',
        'connect.dev.macro.com',
        'connect-dev.macro.com',
      ])
    ).toEqual([
      'connector.dev.macro.com',
      'connect.dev.macro.com',
      'connect-dev.macro.com',
    ]);
    for (const value of [
      [],
      'connector.macro.com',
      ['connector.macro.com', 'connector.macro.com'],
      ['connector.example.com'],
      ['Connector.macro.com'],
      ['https://connector.macro.com'],
      ['macro.com'],
    ]) {
      expect(() => parsePublicHostnames(value)).toThrow(
        'connector-service:publicHostnames'
      );
    }
  });
});
