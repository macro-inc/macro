import { YAML } from 'bun';
import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { generateKeyPairSync } from 'node:crypto';
import { join } from 'node:path';
import {
  DEV_ONLY_KEYS,
  parseExtraTokenPublicKeys,
  parsePublicHostnames,
  parseSettings,
  parseVpcCidr,
  type RawSettings,
} from './settings';

/** A stack file's `config:` map, parsed. */
function stackConfig(stackName: string): Map<string, unknown> {
  const text = readFileSync(
    join(__dirname, `Pulumi.${stackName}.yaml`),
    'utf8'
  );
  const parsed = YAML.parse(text) as { config: Record<string, unknown> };
  return new Map(Object.entries(parsed.config));
}

/** The `connector-service:*` values of a stack file, as readSettings sees them. */
function rawSettings(stackName: string): RawSettings {
  const prefix = 'connector-service:';
  return Object.fromEntries(
    [...stackConfig(stackName)]
      .filter(([key]) => key.startsWith(prefix))
      .map(([key, value]) => [key.slice(prefix.length), value])
  ) as RawSettings;
}

const TEST_PEM = generateKeyPairSync('ec', { namedCurve: 'P-256' })
  .publicKey.export({ type: 'spki', format: 'pem' })
  .toString();

const SHARED_KEYS = [
  'aws:allowedAccountIds',
  'aws:region',
  'connector-service:deployPrincipalArn',
  'connector-service:privateHostname',
  'connector-service:publicHostnames',
  'connector-service:tokenIssuer',
  'connector-service:vpcCidr',
];
const DEV_ONLY = DEV_ONLY_KEYS.map((key) => `connector-service:${key}`);
/** The stack's own Doppler token (a secret set with `pulumi config set --secret`). */
const OPTIONAL_KEYS = ['doppler:dopplerToken'];

describe('stack config', () => {
  const dev = stackConfig('dev');
  const prod = stackConfig('prod');
  const pinned = (config: Map<string, unknown>) =>
    [...config.keys()].filter((key) => !OPTIONAL_KEYS.includes(key)).sort();

  test('carries only data, never sizes, counts or protections', () => {
    expect(pinned(prod)).toEqual(SHARED_KEYS);
    expect(pinned(dev)).toEqual([...SHARED_KEYS, ...DEV_ONLY].sort());
  });

  test('prod sets none of the dev-only keys', () => {
    for (const key of DEV_ONLY) {
      expect(prod.has(key)).toBe(false);
    }
  });

  test('both stack files pass readSettings for their stack', () => {
    const dev = parseSettings(rawSettings('dev'), 'dev');
    expect(dev).toMatchObject({
      servedHostname: 'connector.dev.macro.com',
      tunnelSecurityGroupName: 'gab-opensearch-tunnel',
      tunnelHostname: 'connector-tunnel.dev.macro-internal.com',
      writeCallerConfig: false,
    });
    expect(dev.extraTokenPublicKeys.map((key) => key.kid)).toEqual([
      'devtest-local-1',
    ]);
    expect(parseSettings(rawSettings('prod'), 'prod')).toMatchObject({
      servedHostname: undefined,
      tunnelSecurityGroupName: undefined,
      tunnelHostname: undefined,
      extraTokenPublicKeys: [],
      writeCallerConfig: true,
    });
  });

  test('the two VPCs never overlap', () => {
    const devCidr = parseVpcCidr(String(dev.get('connector-service:vpcCidr')));
    const prodCidr = parseVpcCidr(
      String(prod.get('connector-service:vpcCidr'))
    );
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
    stackConfig(stackName).get('connector-service:publicHostnames')
  );
}

const host = (struct: string, env: 'dev' | 'prod') =>
  new URL(serviceUrl(struct, env)).host;

describe('public hostnames are the OAuth identity hosts', () => {
  // The binary's OAuth identity (redirect_uri, CIMD client IDs) is on these
  // origins: the certificate must cover them, primary first.
  for (const env of ['dev', 'prod'] as const) {
    test(`${env}: ConnectorPublicUrl first, then the legacy host`, () => {
      expect(publicHosts(env)).toEqual([
        ...new Set([
          host('ConnectorPublicUrl', env),
          host('ConnectorLegacyPublicUrl', env),
        ]),
      ]);
    });
  }

  test('pins the origins themselves', () => {
    expect(publicHosts('dev')).toEqual([
      'connect.dev.macro.com',
      'connect-dev.macro.com',
    ]);
    expect(publicHosts('prod')).toEqual(['connect.macro.com']);
  });

  test("dev's served host is ConnectorHostedUrl's; prod serves on its identity host", () => {
    expect(stackConfig('dev').get('connector-service:servedHostname')).toBe(
      host('ConnectorHostedUrl', 'dev')
    );
    expect(host('ConnectorHostedUrl', 'dev')).toBe('connector.dev.macro.com');
    expect(publicHosts('prod')).toContain(host('ConnectorHostedUrl', 'prod'));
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

  const base: RawSettings = {
    vpcCidr: '10.42.0.0/16',
    publicHostnames: ['connect.dev.macro.com'],
    privateHostname: 'connector.dev.macro-internal.com',
    tokenIssuer: 'authentication-service-dev.macro.com',
  };
  const devOnlyValues: Required<
    Pick<RawSettings, (typeof DEV_ONLY_KEYS)[number]>
  > = {
    servedHostname: 'connector.dev.macro.com',
    tunnelSecurityGroupName: 'gab-opensearch-tunnel',
    tunnelHostname: 'connector-tunnel.dev.macro-internal.com',
    extraTokenPublicKeys: [{ kid: 'devtest-a', pem: TEST_PEM }],
    writeCallerConfig: false,
  };

  test('every stack but dev refuses each dev-only key, naming it', () => {
    for (const key of DEV_ONLY_KEYS) {
      const raw = { ...base, [key]: devOnlyValues[key] };
      for (const stackName of ['prod', 'staging', 'Dev', '']) {
        expect(() => parseSettings(raw, stackName)).toThrow(
          `connector-service:${key} is dev only`
        );
      }
      expect(() => parseSettings(raw, 'dev')).not.toThrow();
    }
    // Even the default value: prod's file never names the key.
    expect(() =>
      parseSettings({ ...base, writeCallerConfig: true }, 'prod')
    ).toThrow('connector-service:writeCallerConfig is dev only');
  });

  test('writes caller config unless told not to; only a boolean', () => {
    expect(parseSettings(base, 'dev').writeCallerConfig).toBe(true);
    expect(
      parseSettings({ ...base, writeCallerConfig: false }, 'dev')
        .writeCallerConfig
    ).toBe(false);
    expect(() =>
      parseSettings({ ...base, writeCallerConfig: 'false' }, 'dev')
    ).toThrow('connector-service:writeCallerConfig');
  });

  test('the served host is a macro.com host other than the identity hosts', () => {
    for (const servedHostname of [
      'connect.dev.macro.com',
      'connector.example.com',
      'https://connector.dev.macro.com',
    ]) {
      expect(() => parseSettings({ ...base, servedHostname }, 'dev')).toThrow(
        'connector-service:servedHostname'
      );
    }
    expect(() =>
      parseSettings({ ...base, tunnelHostname: 'connector.macro.com' }, 'dev')
    ).toThrow('connector-service:tunnelHostname');
  });

  test('extra token keys: distinct devtest- kids, PEM public keys only', () => {
    expect(parseExtraTokenPublicKeys(undefined)).toEqual([]);
    expect(
      parseExtraTokenPublicKeys([{ kid: 'devtest-a', pem: TEST_PEM }])
    ).toEqual([{ kid: 'devtest-a', pem: TEST_PEM }]);
    const { privateKey } = generateKeyPairSync('ec', { namedCurve: 'P-256' });
    const privatePem = privateKey
      .export({ type: 'pkcs8', format: 'pem' })
      .toString();
    for (const value of [
      'devtest-a',
      [{ kid: 'prod-a', pem: TEST_PEM }],
      [{ kid: 'devtest-a' }],
      [{ kid: 'devtest-a', pem: privatePem }],
      [{ kid: 'devtest-a', pem: 'not a key' }],
      [
        {
          kid: 'devtest-a',
          pem: '-----BEGIN PUBLIC KEY-----\nAAAA\n-----END PUBLIC KEY-----\n',
        },
      ],
      [
        { kid: 'devtest-a', pem: TEST_PEM },
        { kid: 'devtest-a', pem: TEST_PEM },
      ],
    ]) {
      expect(() => parseExtraTokenPublicKeys(value)).toThrow(
        'connector-service:extraTokenPublicKeys'
      );
    }
  });
});
