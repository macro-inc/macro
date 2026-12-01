// The trust and permission documents of the main-account roles GitHub Actions
// uses to preview and deploy the openbao stacks. Pure, so tests can read them.

export const MAIN_ACCOUNT_ID = '569036502058';
export const OPENBAO_ACCOUNT_ID = '169344408001';
export const REGION = 'us-east-1';
export const REPOSITORY = 'macro-inc/macro';

/** Every role here lives under this path. */
export const ROLE_PATH = '/openbao-ci/';

/** Owned by the prod observability stack (`observability/ci.ts`). */
export const GITHUB_OIDC_PROVIDER_ARN = `arn:aws:iam::${MAIN_ACCOUNT_ID}:oidc-provider/token.actions.githubusercontent.com`;
const GITHUB_OIDC = 'token.actions.githubusercontent.com';

/** The shared VPC the PrivateLink endpoint and its security group live in. */
export const SHARED_VPC_ID = 'vpc-0c7510191d4fc9263';

/** What the openbao stack's main-account resources write logs through. */
export const FIREHOSE_ROLE_ARN = `arn:aws:iam::${MAIN_ACCOUNT_ID}:role/cloudwatch-kinesis-stream-role`;

export type OpenBaoEnvironment = 'dev' | 'prod';

export const ENVIRONMENTS: Record<
  OpenBaoEnvironment,
  { hostname: string; documentStorageRoleName: string }
> = {
  dev: {
    hostname: 'openbao-dev.macro-internal.com',
    documentStorageRoleName: 'cloud-storage-service-role-dev',
  },
  prod: {
    hostname: 'openbao.macro-internal.com',
    documentStorageRoleName: 'cloud-storage-service-role-prod',
  },
};

/** The OpenBao-account role a deploy chains into (account bootstrap §6). */
export function openbaoDeployRoleArn(environment: OpenBaoEnvironment) {
  return `arn:aws:iam::${OPENBAO_ACCOUNT_ID}:role/openbao-deploy/openbao-deploy-${environment}`;
}

/** The read-only OpenBao-account role a preview chains into. */
export const OPENBAO_PREVIEW_ROLE_ARN = `arn:aws:iam::${OPENBAO_ACCOUNT_ID}:role/openbao-deploy/openbao-preview`;

type Statement = Record<string, unknown>;
export type PolicyDocument = { Version: '2012-10-17'; Statement: Statement[] };

/** The workflow that deploys, as GitHub's `job_workflow_ref` names it on `main`. */
export const DEPLOY_WORKFLOW_REF = `${REPOSITORY}/.github/workflows/deploy-openbao.yml@refs/heads/main`;

/**
 * GitHub's OIDC token for this repository, only for `subject`, plus any
 * further exact claims in `claims` (keys without the provider prefix).
 */
export function githubTrustPolicy(
  subject: { operator: 'StringEquals' | 'StringLike'; value: string },
  claims: Record<string, string> = {},
  likeClaims: Record<string, string> = {}
): PolicyDocument {
  const exact: Record<string, string> = { aud: 'sts.amazonaws.com', ...claims };
  if (subject.operator === 'StringEquals') {
    exact.sub = subject.value;
  }
  const prefixed = (entries: Record<string, string>) =>
    Object.fromEntries(
      Object.entries(entries).map(([claim, value]) => [
        `${GITHUB_OIDC}:${claim}`,
        value,
      ])
    );
  const Condition: Record<string, Record<string, string>> = {
    StringEquals: prefixed(exact),
  };
  const like = {
    ...(subject.operator === 'StringLike' ? { sub: subject.value } : {}),
    ...likeClaims,
  };
  if (Object.keys(like).length > 0) {
    Condition.StringLike = prefixed(like);
  }
  return {
    Version: '2012-10-17',
    Statement: [
      {
        Effect: 'Allow',
        Principal: { Federated: GITHUB_OIDC_PROVIDER_ARN },
        Action: 'sts:AssumeRoleWithWebIdentity',
        Condition,
      },
    ],
  };
}

/**
 * A deploy job names its GitHub environment, so its subject is
 * `repo:<repo>:environment:<name>` and carries no ref. The `ref` and
 * `job_workflow_ref` claims pin it to `deploy-openbao.yml` on `main` anyway,
 * on top of the environment's own branch rule and reviewers.
 */
export function deployTrustPolicy(environment: OpenBaoEnvironment) {
  return githubTrustPolicy(
    {
      operator: 'StringEquals',
      value: `repo:${REPOSITORY}:environment:openbao-${environment}`,
    },
    { ref: 'refs/heads/main', job_workflow_ref: DEPLOY_WORKFLOW_REF }
  );
}

/**
 * Any branch of this repository may preview, but only from
 * `deploy-openbao.yml`; previews only read.
 */
export const PREVIEW_TRUST_POLICY = githubTrustPolicy(
  { operator: 'StringLike', value: `repo:${REPOSITORY}:ref:refs/heads/*` },
  {},
  {
    job_workflow_ref: `${REPOSITORY}/.github/workflows/deploy-openbao.yml@refs/heads/*`,
  }
);

const ec2 = (resource: string) =>
  `arn:aws:ec2:${REGION}:${MAIN_ACCOUNT_ID}:${resource}`;

/**
 * Reads a preview or deploy makes in the main account without a refresh: the
 * data sources (zone, caller) and the read-back after each write. Metadata
 * only; nothing here reads objects, log events or secrets.
 */
function readStatements(): Statement[] {
  return [
    {
      Sid: 'ReadMetadata',
      Effect: 'Allow',
      Action: [
        // Not `ec2:Describe*`: that includes instance and launch-template
        // user data across the whole main account.
        'ec2:DescribeVpcs',
        'ec2:DescribeSubnets',
        'ec2:DescribeSecurityGroups',
        'ec2:DescribeSecurityGroupRules',
        'ec2:DescribeVpcEndpoints',
        'ec2:DescribeVpcEndpointServices',
        'ec2:DescribePrefixLists',
        'ec2:DescribeNetworkInterfaces',
        'ec2:DescribeTags',
        'ec2:DescribeAvailabilityZones',
        'route53:GetHostedZone',
        'route53:ListHostedZones',
        'route53:ListHostedZonesByName',
        'route53:ListResourceRecordSets',
        'route53:ListTagsForResource',
        'route53:GetChange',
        'logs:DescribeDestinations',
        // The OpenBao image component asks for a registry token on every run;
        // the token carries no permission of its own.
        'ecr:GetAuthorizationToken',
      ],
      Resource: '*',
    },
  ];
}

/** `openbao-preview-main`: reads, then the read-only OpenBao-account role. */
export function previewPolicy(): PolicyDocument {
  return {
    Version: '2012-10-17',
    Statement: [
      {
        Sid: 'AssumeOpenBaoPreview',
        Effect: 'Allow',
        Action: 'sts:AssumeRole',
        Resource: OPENBAO_PREVIEW_ROLE_ARN,
      },
      ...readStatements(),
    ],
  };
}

/**
 * `openbao-deploy-main-<env>`: exactly the main-account resources the
 * openbao stack manages for this environment, plus the hop into its
 * OpenBao-account role. Everything it creates in EC2 carries the stack's
 * `project` and `environment` tags, and only tagged resources can change.
 * It holds no IAM write but `PassRole` of the Firehose role to Logs: in
 * particular nothing on the document storage role, whose signing statement
 * is `documentStorageSigningPolicy`, applied by hand.
 */
export function deployPolicy(
  environment: OpenBaoEnvironment,
  zoneId: string
): PolicyDocument {
  const { hostname } = ENVIRONMENTS[environment];
  const ownTags = {
    'aws:ResourceTag/project': 'openbao',
    'aws:ResourceTag/environment': environment,
  };
  const requestTags = {
    'aws:RequestTag/project': 'openbao',
    'aws:RequestTag/environment': environment,
  };
  return {
    Version: '2012-10-17',
    Statement: [
      {
        Sid: 'AssumeOpenBaoDeploy',
        Effect: 'Allow',
        Action: 'sts:AssumeRole',
        Resource: openbaoDeployRoleArn(environment),
      },
      ...readStatements(),
      // The vault's name and the certificate's validation records under it.
      {
        Sid: 'OwnDnsRecords',
        Effect: 'Allow',
        Action: 'route53:ChangeResourceRecordSets',
        Resource: `arn:aws:route53:::hostedzone/${zoneId}`,
        Condition: {
          'ForAllValues:StringLike': {
            'route53:ChangeResourceRecordSetsNormalizedRecordNames': [
              hostname,
              `*.${hostname}`,
            ],
          },
          'ForAllValues:StringEquals': {
            'route53:ChangeResourceRecordSetsRecordTypes': [
              'A',
              'AAAA',
              'CNAME',
            ],
          },
        },
      },
      // The Logs destination the OpenBao account's log group subscribes to.
      {
        Sid: 'OwnLogsDestination',
        Effect: 'Allow',
        Action: [
          'logs:PutDestination',
          'logs:PutDestinationPolicy',
          'logs:DeleteDestination',
          'logs:TagResource',
          'logs:UntagResource',
          'logs:ListTagsForResource',
        ],
        Resource: `arn:aws:logs:${REGION}:${MAIN_ACCOUNT_ID}:destination:openbao-${environment}`,
      },
      {
        Sid: 'PassFirehoseRoleToLogs',
        Effect: 'Allow',
        Action: 'iam:PassRole',
        Resource: FIREHOSE_ROLE_ARN,
        Condition: {
          StringEquals: { 'iam:PassedToService': 'logs.amazonaws.com' },
        },
      },
      // The PrivateLink endpoint and its security group, in the shared VPC.
      {
        Sid: 'CreateInSharedVpc',
        Effect: 'Allow',
        Action: [
          'ec2:CreateSecurityGroup',
          'ec2:CreateVpcEndpoint',
          'ec2:ModifyVpcEndpoint',
        ],
        Resource: [ec2(`vpc/${SHARED_VPC_ID}`), ec2('subnet/*')],
      },
      {
        Sid: 'EndpointToOpenBaoAccountService',
        Effect: 'Allow',
        Action: 'ec2:CreateVpcEndpoint',
        Resource: `arn:aws:ec2:${REGION}:${OPENBAO_ACCOUNT_ID}:vpc-endpoint-service/*`,
      },
      {
        Sid: 'CreateTaggedSecurityGroup',
        Effect: 'Allow',
        Action: 'ec2:CreateSecurityGroup',
        Resource: ec2('security-group/*'),
        Condition: { StringEquals: requestTags },
      },
      {
        Sid: 'CreateTaggedEndpointToOpenBaoAccount',
        Effect: 'Allow',
        Action: 'ec2:CreateVpcEndpoint',
        Resource: ec2('vpc-endpoint/*'),
        Condition: {
          StringEquals: {
            ...requestTags,
            'ec2:VpceServiceOwner': OPENBAO_ACCOUNT_ID,
          },
        },
      },
      {
        Sid: 'TagOnCreate',
        Effect: 'Allow',
        Action: 'ec2:CreateTags',
        Resource: [
          ec2('security-group/*'),
          ec2('security-group-rule/*'),
          ec2('vpc-endpoint/*'),
        ],
        Condition: {
          StringEquals: {
            'ec2:CreateAction': [
              'CreateSecurityGroup',
              'CreateVpcEndpoint',
              'AuthorizeSecurityGroupIngress',
              'AuthorizeSecurityGroupEgress',
            ],
          },
        },
      },
      {
        Sid: 'ManageOwnSecurityGroupsAndEndpoints',
        Effect: 'Allow',
        Action: [
          'ec2:AuthorizeSecurityGroupIngress',
          'ec2:AuthorizeSecurityGroupEgress',
          'ec2:RevokeSecurityGroupIngress',
          'ec2:RevokeSecurityGroupEgress',
          'ec2:ModifySecurityGroupRules',
          'ec2:UpdateSecurityGroupRuleDescriptionsIngress',
          'ec2:UpdateSecurityGroupRuleDescriptionsEgress',
          'ec2:DeleteSecurityGroup',
          'ec2:CreateVpcEndpoint',
          'ec2:ModifyVpcEndpoint',
          'ec2:DeleteVpcEndpoints',
          'ec2:CreateTags',
          'ec2:DeleteTags',
        ],
        Resource: [
          ec2('security-group/*'),
          ec2('security-group-rule/*'),
          ec2('vpc-endpoint/*'),
        ],
        Condition: { StringEquals: ownTags },
      },
      // A new rule has no tags until it exists, and the default egress rule
      // a new group gets has none at all; the group's own tags (above) are
      // what admit these.
      {
        Sid: 'RulesOfOwnSecurityGroups',
        Effect: 'Allow',
        Action: [
          'ec2:AuthorizeSecurityGroupIngress',
          'ec2:AuthorizeSecurityGroupEgress',
          'ec2:RevokeSecurityGroupEgress',
        ],
        Resource: ec2('security-group-rule/*'),
      },
    ],
  };
}

/** The inline policy's name on the document storage role. */
export const DOCUMENT_STORAGE_SIGNING_POLICY_NAME =
  'openbao-passwords-jwt-sign';

/**
 * The document storage task role's half of the cross-account grant on the
 * Passwords JWT signing key (the key policy in the openbao stack is the
 * other). Static and applied by hand with this stack, so no CI role ever
 * writes to the document storage role. The key is named by its alias:
 * `kms:ResourceAliases` is evaluated for `Sign` and `GetPublicKey`, across
 * accounts too, and the key's ARN only exists once the openbao stack ran.
 */
export function documentStorageSigningPolicy(
  environment: OpenBaoEnvironment
): PolicyDocument {
  const aliasCondition = {
    'ForAnyValue:StringEquals': {
      'kms:ResourceAliases': `alias/passwords-jwt-${environment}`,
    },
  };
  const keys = `arn:aws:kms:${REGION}:${OPENBAO_ACCOUNT_ID}:key/*`;
  return {
    Version: '2012-10-17',
    Statement: [
      {
        Sid: 'SignPasswordsJwts',
        Effect: 'Allow',
        Action: 'kms:Sign',
        Resource: keys,
        Condition: {
          ...aliasCondition,
          StringEquals: { 'kms:SigningAlgorithm': 'ECDSA_SHA_256' },
        },
      },
      {
        Sid: 'ReadPasswordsJwtPublicKey',
        Effect: 'Allow',
        Action: ['kms:GetPublicKey', 'kms:DescribeKey'],
        Resource: keys,
        Condition: aliasCondition,
      },
    ],
  };
}
