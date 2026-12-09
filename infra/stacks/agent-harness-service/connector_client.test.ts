import { beforeAll, describe, expect, test } from 'bun:test';
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import {
  ConnectorClient,
  parseConnectorClientSettings,
} from './connector_client';

const SERVICE_NAME = 'com.amazonaws.vpce.us-east-1.vpce-svc-0b6c81c40e3f98393';
const SUBNET_ZONES: Record<string, string> = {
  'subnet-a': 'us-east-1a',
  'subnet-b': 'us-east-1b',
  'subnet-c': 'us-east-1c',
};
const DOCUMENT_STORAGE_ROLE =
  'arn:aws:iam::123456789012:role/cloud-storage-service-role-dev';

type Statement = {
  sid: string;
  actions: string[];
  principals: { identifiers: string[] }[];
  conditions?: { variable: string; values: string[] }[];
};

const resources: pulumi.runtime.MockResourceArgs[] = [];
/** Each child's resource options, as the component passed them. */
const childOptions = new Map<string, pulumi.ResourceOptions>();

function unwrap<T>(output: pulumi.Output<T>): Promise<T> {
  return new Promise((resolve) => output.apply(resolve));
}

function build(privateDns: boolean) {
  const role = new aws.iam.Role(`harness-role-${privateDns}`, {
    assumeRolePolicy: '{}',
  });
  return new ConnectorClient(
    `connector-client-${privateDns}`,
    {
      settings: { endpointServiceName: SERVICE_NAME, privateDns },
      stack: 'dev',
      apiHost: 'api.connect.dev.macro.com',
      vpcId: 'vpc-1',
      subnetIds: Object.keys(SUBNET_ZONES),
      harness: { role, securityGroupId: 'sg-harness' },
      documentStorage: {
        roleArn: DOCUMENT_STORAGE_ROLE,
        securityGroupId: 'sg-document-storage',
      },
      tags: {},
    },
    {
      transformations: [
        (child) => {
          childOptions.set(`${child.type}::${child.name}`, child.opts);
          return undefined;
        },
      ],
    }
  );
}

function created(type: string, prefix: string) {
  return resources.filter(
    (resource) => resource.type === type && resource.name.startsWith(prefix)
  );
}

function keyStatements(name: string): Statement[] {
  const key = resources.find(
    (resource) => resource.type === 'aws:kms/key:Key' && resource.name === name
  );
  if (!key) throw new Error(`no key ${name}`);
  return JSON.parse(key.inputs.policy).statements;
}

let client: ConnectorClient;

beforeAll(async () => {
  pulumi.runtime.setAllConfig({ 'aws:region': 'us-east-1' });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        const state: Record<string, unknown> = {
          ...args.inputs,
          arn: `arn:aws:mock:us-east-1:123456789012:${args.name}`,
          keyId: `${args.name}-id`,
          zoneId: `${args.name}-zone`,
        };
        if (args.type === 'aws:ec2/vpcEndpoint:VpcEndpoint') {
          state.dnsEntries = [
            { dnsName: 'vpce-1.vpce-svc.amazonaws.com', hostedZoneId: 'Z1' },
          ];
        }
        return { id: `${args.name}-id`, state };
      },
      call(args) {
        switch (args.token) {
          case 'aws:index/getCallerIdentity:getCallerIdentity':
            return { accountId: '123456789012' };
          case 'aws:iam/getPolicyDocument:getPolicyDocument':
            return { json: JSON.stringify(args.inputs) };
          case 'aws:ec2/getVpcEndpointService:getVpcEndpointService':
            return { availabilityZones: ['us-east-1a', 'us-east-1c'] };
          case 'aws:ec2/getSubnet:getSubnet':
            return {
              id: args.inputs.id,
              availabilityZone: SUBNET_ZONES[args.inputs.id],
            };
          default:
            return args.inputs;
        }
      },
    },
    'agent-harness-service',
    'dev',
    false
  );
  client = build(false);
  build(true);
  await unwrap(
    pulumi
      .all([
        client.endpoint.id,
        ...client.harnessDopplerSecrets.map((secret) => secret.value),
      ])
      .apply(() => undefined)
  );
  // Let the remaining registrations settle.
  await new Promise((resolve) => setTimeout(resolve, 50));
});

describe('parseConnectorClientSettings', () => {
  test('unset declares nothing', () => {
    expect(parseConnectorClientSettings(undefined)).toBeUndefined();
  });

  test('defaults privateDns off', () => {
    expect(
      parseConnectorClientSettings({ endpointServiceName: SERVICE_NAME })
    ).toEqual({ endpointServiceName: SERVICE_NAME, privateDns: false });
  });

  test('refuses a malformed service name', () => {
    expect(() =>
      parseConnectorClientSettings({ endpointServiceName: 'vpce-svc-1' })
    ).toThrow();
  });
});

describe('ConnectorClient', () => {
  test('signing keys are P-256 and only their owner signs', () => {
    for (const [name, owner] of [
      ['connector-client-false-harness-signing-key', 'harness-role-false'],
      ['connector-client-false-document-storage-signing-key', 'cloud-storage'],
    ]) {
      const key = resources.find((resource) => resource.name === name);
      expect(key?.inputs.customerMasterKeySpec).toBe('ECC_NIST_P256');
      expect(key?.inputs.keyUsage).toBe('SIGN_VERIFY');
      const statements = keyStatements(name);
      const signers = statements
        .filter((statement) => statement.actions.includes('kms:Sign'))
        .flatMap((statement) =>
          statement.principals.flatMap((principal) => principal.identifiers)
        );
      expect(signers).toHaveLength(1);
      expect(signers[0]).toContain(owner);
      const readers = statements
        .filter((statement) => statement.actions.includes('kms:GetPublicKey'))
        .flatMap((statement) =>
          statement.principals.flatMap((principal) => principal.identifiers)
        );
      expect(readers.some((arn) => arn.includes('harness-role-false'))).toBe(
        true
      );
      const admin = statements.find(
        (statement) => statement.sid === 'AllowAccountKeyAdministration'
      );
      expect(admin?.actions).not.toContain('kms:Sign');
    }
  });

  test('the grant key is bound to the connector-grant purpose', () => {
    const statements = keyStatements('connector-client-false-grant-key');
    const sealing = statements.find(
      (statement) => statement.sid === 'AllowGrantSealing'
    );
    expect(sealing?.actions).toEqual(['kms:Encrypt', 'kms:Decrypt']);
    expect(sealing?.conditions).toEqual([
      {
        test: 'StringEquals',
        variable: 'kms:EncryptionContext:macro:purpose',
        values: ['connector-grant'],
      },
    ] as never);
    expect(sealing?.principals[0].identifiers).toContain(DOCUMENT_STORAGE_ROLE);
  });

  test('the endpoint takes only subnets in the service zones', async () => {
    const endpoint = created(
      'aws:ec2/vpcEndpoint:VpcEndpoint',
      'connector-client-false'
    );
    expect(endpoint).toHaveLength(1);
    expect(endpoint[0].inputs.subnetIds).toEqual(['subnet-a', 'subnet-c']);
    expect(endpoint[0].inputs.privateDnsEnabled).toBe(false);
  });

  test('443 only, from the two services', () => {
    const rules = created(
      'aws:vpc/securityGroupIngressRule:SecurityGroupIngressRule',
      'connector-client-false'
    );
    expect(
      rules.map((rule) => rule.inputs.referencedSecurityGroupId).sort()
    ).toEqual(['sg-document-storage', 'sg-harness']);
    for (const rule of rules) {
      expect([rule.inputs.fromPort, rule.inputs.toPort]).toEqual([443, 443]);
    }
  });

  test('a private zone aliases the API host until private DNS is verified', () => {
    expect(
      created('aws:route53/zone:Zone', 'connector-client-false')
    ).toHaveLength(1);
    const record = created(
      'aws:route53/record:Record',
      'connector-client-false'
    );
    expect(record[0].inputs.name).toBe('api.connect.dev.macro.com');
    expect(record[0].inputs.aliases[0].name).toBe(
      'vpce-1.vpce-svc.amazonaws.com'
    );
    expect(
      created('aws:route53/zone:Zone', 'connector-client-true')
    ).toHaveLength(0);
  });

  test('writes the harness values but never the switch', () => {
    const names = created(
      'doppler:index/secret:Secret',
      'connector-client-false'
    )
      .filter((secret) => secret.inputs.config === 'dev')
      .map((secret) => secret.inputs.name);
    expect(new Set(names)).toEqual(
      new Set([
        'CONNECTOR_SIGNING_KMS_KEY_ID',
        'CONNECTOR_GRANT_KMS_KEY_ID',
        'CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS',
      ])
    );
  });

  test('every resource is protected, so a deploy without the component deletes none', () => {
    const children = [...childOptions].filter(
      ([key]) =>
        key.includes('::connector-client-false-') &&
        !key.startsWith('macro:components:')
    );
    // Keys, aliases, role policies, the group and its rules, the endpoint,
    // the zone and its record, and the Doppler values.
    expect(children.length).toBe(17);
    for (const [key, options] of children) {
      expect([key, options.protect]).toEqual([key, true]);
      expect([key, options.retainOnDelete]).toEqual([key, undefined]);
    }
  });
});
