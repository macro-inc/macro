export const MAIN_ACCOUNT_ID = '569036502058';
export const REGION = 'us-east-1';
export const REPOSITORY = 'macro-inc/macro-internal';
export const REPOSITORY_ID = '1488978957';
export const ROLE_PATH = '/releases/';
export const RELEASES_BUCKET_NAME = 'macro-releases-prod';
export const LOGS_BUCKET_NAME = 'macro-releases-cf-logs-prod';
export const RELEASES_HOSTNAME = 'releases.macro.com';
export const CLOUD_TRAIL_LOG_PREFIX = 'cloudtrail';

const GITHUB_OIDC = 'token.actions.githubusercontent.com';
export const GITHUB_OIDC_PROVIDER_ARN = `arn:aws:iam::${MAIN_ACCOUNT_ID}:oidc-provider/${GITHUB_OIDC}`;

const VERSION = '2012-10-17';
const CLOUD_TRAIL_PRINCIPAL = { Service: 'cloudtrail.amazonaws.com' };
const PUBLISHER_PRINCIPAL = { Federated: GITHUB_OIDC_PROVIDER_ARN };
const PUBLISHER_TRUST_ACTION = 'sts:AssumeRoleWithWebIdentity';
const PUBLISHER_CLAIMS = {
  [`${GITHUB_OIDC}:aud`]: 'sts.amazonaws.com',
  [`${GITHUB_OIDC}:repository_id`]: REPOSITORY_ID,
};

export function tlsOnlyBucketPolicy(bucketArn: string) {
  return {
    Version: VERSION,
    Statement: [
      {
        Sid: 'DenyInsecureTransport',
        Effect: 'Deny',
        Principal: '*',
        Action: 's3:*',
        Resource: [bucketArn, `${bucketArn}/*`],
        Condition: { Bool: { 'aws:SecureTransport': 'false' } },
      },
    ],
  };
}

export function logsBucketPolicy(logsBucketArn: string, trailArn: string) {
  return {
    Version: VERSION,
    Statement: [
      ...tlsOnlyBucketPolicy(logsBucketArn).Statement,
      {
        Sid: 'AllowCloudTrailAclCheck',
        Effect: 'Allow',
        Principal: CLOUD_TRAIL_PRINCIPAL,
        Action: 's3:GetBucketAcl',
        Resource: logsBucketArn,
        Condition: { StringEquals: { 'AWS:SourceArn': trailArn } },
      },
      {
        Sid: 'AllowCloudTrailDelivery',
        Effect: 'Allow',
        Principal: CLOUD_TRAIL_PRINCIPAL,
        Action: 's3:PutObject',
        Resource: `${logsBucketArn}/${CLOUD_TRAIL_LOG_PREFIX}/AWSLogs/${MAIN_ACCOUNT_ID}/*`,
        Condition: {
          StringEquals: {
            'AWS:SourceArn': trailArn,
            's3:x-amz-acl': 'bucket-owner-full-control',
          },
        },
      },
    ],
  };
}

export function cloudTrailLogsTrustPolicy(trailArn: string) {
  return {
    Version: VERSION,
    Statement: [
      {
        Effect: 'Allow',
        Principal: CLOUD_TRAIL_PRINCIPAL,
        Action: 'sts:AssumeRole',
        Condition: { StringEquals: { 'AWS:SourceArn': trailArn } },
      },
    ],
  };
}

export function cloudTrailLogsPolicy(logGroupArn: string) {
  return {
    Version: VERSION,
    Statement: [
      {
        Effect: 'Allow',
        Action: ['logs:CreateLogStream', 'logs:PutLogEvents'],
        Resource: `${logGroupArn}:*`,
      },
    ],
  };
}

export function unexpectedWriteMetricFilterPattern(allowedRoleNames: string[]) {
  const eventNames = [
    'PutObject',
    'CompleteMultipartUpload',
    'CopyObject',
    'PutObjectRetention',
    'DeleteObject',
    'DeleteObjectVersion',
  ];
  const writes = eventNames
    .map((eventName) => `$.eventName = "${eventName}"`)
    .join(' || ');
  const s3Writes = `($.eventSource = "s3.amazonaws.com") && (${writes})`;
  if (allowedRoleNames.length === 0) {
    return `{ ${s3Writes} }`;
  }

  const issuer = '$.userIdentity.sessionContext.sessionIssuer.arn';
  // CloudTrail records issuer ARNs with paths in some events. Accept both
  // exact forms for these role names in the publishing account.
  const roleArns = allowedRoleNames.flatMap((roleName) => [
    `arn:aws:iam::${MAIN_ACCOUNT_ID}:role/${roleName}`,
    `arn:aws:iam::${MAIN_ACCOUNT_ID}:role${ROLE_PATH}${roleName}`,
  ]);
  const unexpectedIssuer = roleArns
    .map((arn) => `${issuer} != "${arn}"`)
    .join(' && ');
  return `{ ${s3Writes} && ((${issuer} NOT EXISTS) || (${unexpectedIssuer})) }`;
}

export function releasesBucketPolicy(
  bucketArn: string,
  distributionArn: string
) {
  return {
    Version: VERSION,
    Statement: [
      {
        Sid: 'AllowCloudFrontRead',
        Effect: 'Allow',
        Principal: { Service: 'cloudfront.amazonaws.com' },
        Action: 's3:GetObject',
        Resource: `${bucketArn}/*`,
        Condition: { StringEquals: { 'AWS:SourceArn': distributionArn } },
      },
      ...tlsOnlyBucketPolicy(bucketArn).Statement,
    ],
  };
}

export function releasePublishTrustPolicy() {
  return {
    Version: VERSION,
    Statement: [
      {
        Effect: 'Allow',
        Principal: PUBLISHER_PRINCIPAL,
        Action: PUBLISHER_TRUST_ACTION,
        Condition: {
          StringEquals: {
            ...PUBLISHER_CLAIMS,
            [`${GITHUB_OIDC}:sub`]: `repo:${REPOSITORY}:environment:releases-publish`,
          },
          StringLike: {
            [`${GITHUB_OIDC}:ref`]: 'refs/tags/v*',
            [`${GITHUB_OIDC}:job_workflow_ref`]: [
              `${REPOSITORY}/.github/workflows/build_desktop_on_tag.yml@refs/tags/v*`,
              `${REPOSITORY}/.github/workflows/build_agent_daemon_on_tag.yml@refs/tags/v*`,
              `${REPOSITORY}/.github/workflows/android-apk-on-release.yml@refs/tags/v*`,
            ],
          },
        },
      },
    ],
  };
}

function listReleasePrefixes(bucketArn: string, prefixes: string[]) {
  return {
    Sid: 'ListPublisherPrefixes',
    Effect: 'Allow',
    Action: 's3:ListBucket',
    Resource: bucketArn,
    Condition: { StringLike: { 's3:prefix': prefixes } },
  };
}

function denyReleaseDeletion(bucketArn: string) {
  return {
    Sid: 'DenyReleaseDeletion',
    Effect: 'Deny',
    Action: [
      's3:DeleteObject',
      's3:DeleteObjectVersion',
      's3:BypassGovernanceRetention',
      's3:PutBucketPolicy',
      's3:DeleteBucket',
    ],
    Resource: [bucketArn, `${bucketArn}/*`],
  };
}

export function releasePublishPolicy(
  bucketArn: string,
  distributionArn: string
) {
  const productPrefixes = ['desktop', 'macrod', 'android'];
  return {
    Version: VERSION,
    Statement: [
      {
        Sid: 'PublishProductObjects',
        Effect: 'Allow',
        Action: ['s3:PutObject', 's3:GetObject'],
        Resource: productPrefixes.map((prefix) => `${bucketArn}/${prefix}/*`),
      },
      {
        Sid: 'RetainVersionedReleases',
        Effect: 'Allow',
        Action: 's3:PutObjectRetention',
        Resource: productPrefixes.map(
          (prefix) => `${bucketArn}/${prefix}/releases/*`
        ),
      },
      {
        Sid: 'InvalidateReleaseDistribution',
        Effect: 'Allow',
        Action: 'cloudfront:CreateInvalidation',
        Resource: distributionArn,
      },
      listReleasePrefixes(
        bucketArn,
        productPrefixes.map((prefix) => `${prefix}/*`)
      ),
      denyReleaseDeletion(bucketArn),
    ],
  };
}

export function cefPublishTrustPolicy() {
  return {
    Version: VERSION,
    Statement: [
      {
        Effect: 'Allow',
        Principal: PUBLISHER_PRINCIPAL,
        Action: PUBLISHER_TRUST_ACTION,
        Condition: {
          StringEquals: {
            ...PUBLISHER_CLAIMS,
            [`${GITHUB_OIDC}:sub`]: `repo:${REPOSITORY}:environment:releases-cef-publish`,
            [`${GITHUB_OIDC}:ref`]: 'refs/heads/main',
            [`${GITHUB_OIDC}:job_workflow_ref`]: `${REPOSITORY}/.github/workflows/build_cef_codecs.yml@refs/heads/main`,
          },
        },
      },
    ],
  };
}

export function cefPublishPolicy(bucketArn: string) {
  return {
    Version: VERSION,
    Statement: [
      {
        Sid: 'PublishCefCodecs',
        Effect: 'Allow',
        Action: ['s3:PutObject', 's3:GetObject', 's3:PutObjectRetention'],
        Resource: `${bucketArn}/cef-codecs/*`,
      },
      listReleasePrefixes(bucketArn, ['cef-codecs/*']),
      denyReleaseDeletion(bucketArn),
    ],
  };
}
