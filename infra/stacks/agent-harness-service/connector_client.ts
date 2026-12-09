import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import * as doppler from '@pulumiverse/doppler';

/**
 * Macro as an OAuth client of the connector service (macro-inc/connect):
 * the KMS keys the agent harness and document storage sign client assertions
 * with, the key that seals connector refresh tokens in `connector_grants`,
 * and the PrivateLink endpoint that reaches the connector's private API from
 * Macro's VPC.
 *
 * The switch is `CONNECTOR_CLIENT_ID` in Doppler, which this stack never
 * writes: without it the values written here are unused.
 */
export type ConnectorClientSettings = {
  /** The connector's private API endpoint service (`com.amazonaws.vpce.<region>.vpce-svc-<hex>`). */
  endpointServiceName: string;
  /**
   * Use the endpoint service's verified private DNS name. Until the connector
   * side has verified it, leave this off: a private zone in Macro's VPC
   * aliases the API host to the endpoint instead.
   */
  privateDns?: boolean;
};

export type ConnectorClientArgs = {
  settings: ConnectorClientSettings;
  /** `ENVIRONMENT`: `dev` or `prod`. */
  stack: string;
  /** The connector's private API host (`CONNECTOR_API_URL`'s host). */
  apiHost: string;
  vpcId: pulumi.Input<string>;
  /** The private subnets the agent harness and document storage run in. */
  subnetIds: pulumi.Input<string>[];
  harness: {
    role: aws.iam.Role;
    securityGroupId: pulumi.Input<string>;
  };
  documentStorage: {
    roleArn: pulumi.Input<string>;
    securityGroupId: pulumi.Input<string>;
  };
  tags: Record<string, string>;
};

/** `macro_kms`'s encryption context key for a ciphertext's purpose. */
const PURPOSE_CONTEXT_KEY = 'kms:EncryptionContext:macro:purpose';
/** `connectors_outbound::connector::grants`'s purpose. */
const GRANT_PURPOSE = 'connector-grant';
/** ES256, the only algorithm the connector accepts for client assertions. */
const SIGNING_ALGORITHM = 'ECDSA_SHA_256';
const HTTPS_PORT = 443;

const SERVICE_ENDPOINT_PATTERN =
  /^com\.amazonaws\.vpce\.[a-z0-9-]+\.vpce-svc-[0-9a-f]{17}$/;

/** Account administrators manage the keys; none of these actions use one. */
const KEY_ADMINISTRATION_ACTIONS = [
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
];

/** The stack config `connector_client`, validated, or `undefined` when unset. */
export function parseConnectorClientSettings(
  value: unknown
): ConnectorClientSettings | undefined {
  if (value === undefined || value === null) {
    return undefined;
  }
  const settings = value as Partial<ConnectorClientSettings>;
  if (
    typeof settings.endpointServiceName !== 'string' ||
    !SERVICE_ENDPOINT_PATTERN.test(settings.endpointServiceName)
  ) {
    throw new Error(
      'connector_client.endpointServiceName must be com.amazonaws.vpce.<region>.vpce-svc-<17 hex>'
    );
  }
  if (
    settings.privateDns !== undefined &&
    typeof settings.privateDns !== 'boolean'
  ) {
    throw new Error('connector_client.privateDns must be a boolean');
  }
  return {
    endpointServiceName: settings.endpointServiceName,
    privateDns: settings.privateDns ?? false,
  };
}

export class ConnectorClient extends pulumi.ComponentResource {
  public harnessSigningKey: aws.kms.Key;
  public documentStorageSigningKey: aws.kms.Key;
  public grantKey: aws.kms.Key;
  public endpoint: aws.ec2.VpcEndpoint;
  /** The Doppler values this stack writes into the harness's project. */
  public harnessDopplerSecrets: doppler.Secret[];

  constructor(
    name: string,
    args: ConnectorClientArgs,
    opts?: pulumi.ComponentResourceOptions
  ) {
    super('macro:components:ConnectorClient', name, {}, opts);
    // Every resource here is protected, in every stack: a deploy of code
    // without this component (a hotfix branch cut before it) fails on them
    // and deletes none, so they stay in AWS, Doppler and state, and the next
    // deploy that declares the component is a no-op. Removing one on purpose
    // takes `pulumi state unprotect` first.
    const kept: pulumi.CustomResourceOptions = {
      parent: this,
      protect: true,
    };
    const { stack, tags } = args;
    const harnessRoleArn = args.harness.role.arn;
    const documentStorageRoleArn = args.documentStorage.roleArn;
    const accountId = aws.getCallerIdentityOutput(
      {},
      { parent: this }
    ).accountId;
    const accountRootArn = pulumi.interpolate`arn:aws:iam::${accountId}:root`;
    const administration = {
      sid: 'AllowAccountKeyAdministration',
      effect: 'Allow',
      principals: [{ type: 'AWS', identifiers: [accountRootArn] }],
      actions: KEY_ADMINISTRATION_ACTIONS,
      resources: ['*'],
    };

    const signingKey = (
      resourceName: string,
      owner: string,
      ownerRoleArn: pulumi.Input<string>
    ) => {
      const key = new aws.kms.Key(
        `${name}-${resourceName}`,
        {
          description: `Connector client assertion signing key for ${owner} (${stack})`,
          customerMasterKeySpec: 'ECC_NIST_P256',
          keyUsage: 'SIGN_VERIFY',
          deletionWindowInDays: 30,
          policy: aws.iam.getPolicyDocumentOutput(
            {
              statements: [
                administration,
                {
                  sid: 'AllowOwnerSign',
                  effect: 'Allow',
                  principals: [{ type: 'AWS', identifiers: [ownerRoleArn] }],
                  actions: ['kms:Sign'],
                  resources: ['*'],
                  conditions: [
                    {
                      test: 'StringEquals',
                      variable: 'kms:SigningAlgorithm',
                      values: [SIGNING_ALGORITHM],
                    },
                  ],
                },
                {
                  // The owner reads its key's kid; the harness publishes
                  // every client key at /connectors/jwks.json.
                  sid: 'AllowReadPublicKey',
                  effect: 'Allow',
                  principals: [
                    {
                      type: 'AWS',
                      identifiers: [ownerRoleArn, harnessRoleArn],
                    },
                  ],
                  actions: ['kms:GetPublicKey'],
                  resources: ['*'],
                },
              ],
            },
            { parent: this }
          ).json,
          tags,
        },
        kept
      );
      new aws.kms.Alias(
        `${name}-${resourceName}-alias`,
        {
          name: `alias/${owner}-connector-signing-${stack}`,
          targetKeyId: key.keyId,
        },
        kept
      );
      return key;
    };

    this.harnessSigningKey = signingKey(
      'harness-signing-key',
      'agent-harness-service',
      harnessRoleArn
    );
    this.documentStorageSigningKey = signingKey(
      'document-storage-signing-key',
      'document-storage-service',
      documentStorageRoleArn
    );

    const grantRoleArns = [harnessRoleArn, documentStorageRoleArn];
    this.grantKey = new aws.kms.Key(
      `${name}-grant-key`,
      {
        description: `Connector grant refresh token sealing key (${stack})`,
        deletionWindowInDays: 30,
        enableKeyRotation: true,
        policy: aws.iam.getPolicyDocumentOutput(
          {
            statements: [
              administration,
              {
                sid: 'AllowGrantSealing',
                effect: 'Allow',
                principals: [{ type: 'AWS', identifiers: grantRoleArns }],
                actions: ['kms:Encrypt', 'kms:Decrypt'],
                resources: ['*'],
                conditions: [
                  {
                    test: 'StringEquals',
                    variable: PURPOSE_CONTEXT_KEY,
                    values: [GRANT_PURPOSE],
                  },
                ],
              },
            ],
          },
          { parent: this }
        ).json,
        tags,
      },
      kept
    );
    new aws.kms.Alias(
      `${name}-grant-key-alias`,
      {
        name: `alias/connector-grant-${stack}`,
        targetKeyId: this.grantKey.keyId,
      },
      kept
    );

    // Task-role statements, mirroring the key policies.
    const grantStatement: aws.iam.PolicyStatement = {
      Effect: 'Allow',
      Action: ['kms:Encrypt', 'kms:Decrypt'],
      Resource: this.grantKey.arn,
      Condition: { StringEquals: { [PURPOSE_CONTEXT_KEY]: GRANT_PURPOSE } },
    };
    const signStatement = (key: aws.kms.Key): aws.iam.PolicyStatement => ({
      Effect: 'Allow',
      Action: ['kms:Sign'],
      Resource: key.arn,
      Condition: {
        StringEquals: { 'kms:SigningAlgorithm': SIGNING_ALGORITHM },
      },
    });
    const harnessKmsPolicy = new aws.iam.RolePolicy(
      `${name}-harness-kms`,
      {
        role: args.harness.role.id,
        policy: {
          Version: '2012-10-17',
          Statement: [
            signStatement(this.harnessSigningKey),
            {
              Effect: 'Allow',
              Action: ['kms:GetPublicKey'],
              Resource: [
                this.harnessSigningKey.arn,
                this.documentStorageSigningKey.arn,
              ],
            },
            grantStatement,
          ],
        },
      },
      kept
    );
    new aws.iam.RolePolicy(
      `${name}-document-storage-kms`,
      {
        // The role belongs to the cloud-storage-service stack, which manages
        // no inline policies, so this one is additive.
        role: pulumi
          .output(documentStorageRoleArn)
          .apply((arn) => arn.split('/').pop() as string),
        policy: {
          Version: '2012-10-17',
          Statement: [
            signStatement(this.documentStorageSigningKey),
            {
              Effect: 'Allow',
              Action: ['kms:GetPublicKey'],
              Resource: this.documentStorageSigningKey.arn,
            },
            grantStatement,
          ],
        },
      },
      kept
    );

    // ── PrivateLink to the connector's private API ─────────────────────────
    const endpointSg = new aws.ec2.SecurityGroup(
      `${name}-endpoint-sg`,
      {
        name: `connector-api-endpoint-${stack}`,
        vpcId: args.vpcId,
        description: `Connector private API endpoint (${stack}): 443 from the agent harness and document storage`,
        tags,
      },
      kept
    );
    for (const [source, securityGroupId] of [
      ['harness', args.harness.securityGroupId],
      ['document-storage', args.documentStorage.securityGroupId],
    ] as const) {
      new aws.vpc.SecurityGroupIngressRule(
        `${name}-endpoint-from-${source}`,
        {
          securityGroupId: endpointSg.id,
          description: `HTTPS from ${source}`,
          referencedSecurityGroupId: securityGroupId,
          ipProtocol: 'tcp',
          fromPort: HTTPS_PORT,
          toPort: HTTPS_PORT,
          tags,
        },
        kept
      );
    }

    // The connector's NLB runs in two zones only (by zone ID, which this
    // lookup maps to this account's zone names); the endpoint takes the
    // subnets in those, and tasks in other zones reach it across zones.
    const endpointService = aws.ec2.getVpcEndpointServiceOutput(
      { serviceName: args.settings.endpointServiceName },
      { parent: this }
    );
    const subnetIds = pulumi
      .all([
        endpointService.availabilityZones,
        pulumi.all(
          args.subnetIds.map((id) =>
            aws.ec2
              .getSubnetOutput({ id }, { parent: this })
              .apply((subnet) => ({
                id: subnet.id,
                zone: subnet.availabilityZone,
              }))
          )
        ),
      ])
      .apply(([zones, subnets]) => {
        const matching = subnets
          .filter((subnet) => zones.includes(subnet.zone))
          .map((subnet) => subnet.id);
        if (matching.length === 0) {
          throw new Error(
            `no subnet is in a zone the connector's endpoint service supports (${zones.join(', ')})`
          );
        }
        return matching;
      });

    const privateDns = args.settings.privateDns ?? false;
    this.endpoint = new aws.ec2.VpcEndpoint(
      `${name}-endpoint`,
      {
        vpcId: args.vpcId,
        serviceName: args.settings.endpointServiceName,
        vpcEndpointType: 'Interface',
        subnetIds,
        securityGroupIds: [endpointSg.id],
        // The connector accepts each connection by hand; until then the
        // endpoint is pendingAcceptance and nothing reaches the service.
        privateDnsEnabled: privateDns,
        tags: { ...tags, Name: `connector-api-${stack}` },
      },
      kept
    );

    if (!privateDns) {
      // The endpoint service's private DNS name is not verified yet, so the
      // VPC resolves the API host through its own zone instead.
      const zone = new aws.route53.Zone(
        `${name}-api-zone`,
        {
          name: args.apiHost,
          comment: `Connector private API (${stack}) through PrivateLink`,
          vpcs: [{ vpcId: args.vpcId }],
          tags,
        },
        kept
      );
      const dnsEntry = this.endpoint.dnsEntries.apply((entries) => {
        if (entries.length === 0) {
          throw new Error('the connector API endpoint has no DNS entries');
        }
        return entries[0];
      });
      new aws.route53.Record(
        `${name}-api-alias`,
        {
          zoneId: zone.zoneId,
          name: args.apiHost,
          type: 'A',
          aliases: [
            {
              name: dnsEntry.apply((entry) => entry.dnsName as string),
              zoneId: dnsEntry.apply((entry) => entry.hostedZoneId as string),
              evaluateTargetHealth: false,
            },
          ],
        },
        kept
      );
    }

    // ── The harness's Doppler values (inert without CONNECTOR_CLIENT_ID) ───
    const dopplerConfig = stack === 'prod' ? 'prd' : 'dev';
    this.harnessDopplerSecrets = Object.entries({
      CONNECTOR_SIGNING_KMS_KEY_ID: this.harnessSigningKey.arn,
      CONNECTOR_GRANT_KMS_KEY_ID: this.grantKey.arn,
      CONNECTOR_CLIENT_JWKS_KMS_KEY_IDS: pulumi.interpolate`${this.harnessSigningKey.arn},${this.documentStorageSigningKey.arn}`,
    }).map(
      ([key, value]) =>
        new doppler.Secret(
          `${name}-${key}`,
          {
            project: 'agent-harness-service',
            config: dopplerConfig,
            name: key,
            value,
          },
          // The harness refuses to start when a key it publishes is
          // unreadable, so its permissions land before the value does.
          { ...kept, dependsOn: [harnessKmsPolicy] }
        )
    );

    this.registerOutputs({});
  }
}
