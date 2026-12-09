import { describe, expect, test } from 'bun:test';
import {
  cefPublishPolicy,
  cefPublishTrustPolicy,
  cloudTrailLogsPolicy,
  cloudTrailLogsTrustPolicy,
  logsBucketPolicy,
  releasePublishPolicy,
  releasePublishTrustPolicy,
  releasesBucketPolicy,
  unexpectedWriteMetricFilterPattern,
} from './policies';

const BUCKET_ARN = 'arn:aws:s3:::example-release-artifacts';
const DISTRIBUTION_ARN =
  'arn:aws:cloudfront::123456789012:distribution/EXAMPLE';
const OIDC_PRINCIPAL = {
  Federated:
    'arn:aws:iam::569036502058:oidc-provider/token.actions.githubusercontent.com',
};

describe('release publisher', () => {
  test('trusts only the named environment and release workflows on v* tags', () => {
    expect(releasePublishTrustPolicy()).toEqual({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Principal: OIDC_PRINCIPAL,
          Action: 'sts:AssumeRoleWithWebIdentity',
          Condition: {
            StringEquals: {
              'token.actions.githubusercontent.com:aud': 'sts.amazonaws.com',
              'token.actions.githubusercontent.com:repository_id': '1488978957',
              'token.actions.githubusercontent.com:sub':
                'repo:macro-inc/macro-internal:environment:releases-publish',
            },
            StringLike: {
              'token.actions.githubusercontent.com:ref': 'refs/tags/v*',
              'token.actions.githubusercontent.com:job_workflow_ref': [
                'macro-inc/macro-internal/.github/workflows/build_desktop_on_tag.yml@refs/tags/v*',
                'macro-inc/macro-internal/.github/workflows/build_agent_daemon_on_tag.yml@refs/tags/v*',
                'macro-inc/macro-internal/.github/workflows/android-apk-on-release.yml@refs/tags/v*',
              ],
            },
          },
        },
      ],
    });
  });

  test('can list and write product artifacts, retain versioned releases, and invalidate their distribution', () => {
    const allows = releasePublishPolicy(BUCKET_ARN, DISTRIBUTION_ARN)
      .Statement.filter((statement) => statement.Effect === 'Allow')
      .map(({ Action, Resource, Condition }) => ({
        Action,
        Resource,
        Condition,
      }));

    expect(allows).toEqual([
      {
        Action: ['s3:PutObject', 's3:GetObject'],
        Resource: [
          `${BUCKET_ARN}/desktop/*`,
          `${BUCKET_ARN}/macrod/*`,
          `${BUCKET_ARN}/android/*`,
        ],
      },
      {
        Action: 's3:PutObjectRetention',
        Resource: [
          `${BUCKET_ARN}/desktop/releases/*`,
          `${BUCKET_ARN}/macrod/releases/*`,
          `${BUCKET_ARN}/android/releases/*`,
        ],
      },
      {
        Action: 'cloudfront:CreateInvalidation',
        Resource: DISTRIBUTION_ARN,
      },
      {
        Action: 's3:ListBucket',
        Resource: BUCKET_ARN,
        Condition: {
          StringLike: { 's3:prefix': ['desktop/*', 'macrod/*', 'android/*'] },
        },
      },
    ]);
  });
});

describe('CEF publisher', () => {
  test('trusts only the CEF workflow and environment on main', () => {
    expect(cefPublishTrustPolicy()).toEqual({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Principal: OIDC_PRINCIPAL,
          Action: 'sts:AssumeRoleWithWebIdentity',
          Condition: {
            StringEquals: {
              'token.actions.githubusercontent.com:aud': 'sts.amazonaws.com',
              'token.actions.githubusercontent.com:repository_id': '1488978957',
              'token.actions.githubusercontent.com:sub':
                'repo:macro-inc/macro-internal:environment:releases-cef-publish',
              'token.actions.githubusercontent.com:ref': 'refs/heads/main',
              'token.actions.githubusercontent.com:job_workflow_ref':
                'macro-inc/macro-internal/.github/workflows/build_cef_codecs.yml@refs/heads/main',
            },
          },
        },
      ],
    });
  });

  test('can only list, write, and retain CEF codec objects', () => {
    const allows = cefPublishPolicy(BUCKET_ARN)
      .Statement.filter((statement) => statement.Effect === 'Allow')
      .map(({ Action, Resource, Condition }) => ({
        Action,
        Resource,
        Condition,
      }));

    expect(allows).toEqual([
      {
        Action: ['s3:PutObject', 's3:GetObject', 's3:PutObjectRetention'],
        Resource: `${BUCKET_ARN}/cef-codecs/*`,
      },
      {
        Action: 's3:ListBucket',
        Resource: BUCKET_ARN,
        Condition: { StringLike: { 's3:prefix': ['cef-codecs/*'] } },
      },
    ]);
  });
});

for (const [publisher, policy] of [
  ['release', releasePublishPolicy(BUCKET_ARN, DISTRIBUTION_ARN)],
  ['CEF', cefPublishPolicy(BUCKET_ARN)],
] as const) {
  test(`${publisher} publisher explicitly denies destructive bucket and object operations`, () => {
    const denies = policy.Statement.filter(
      (statement) => statement.Effect === 'Deny'
    );

    expect(denies).toEqual([
      {
        Sid: 'DenyReleaseDeletion',
        Effect: 'Deny',
        Action: [
          's3:DeleteObject',
          's3:DeleteObjectVersion',
          's3:BypassGovernanceRetention',
          's3:PutBucketPolicy',
          's3:DeleteBucket',
        ],
        Resource: [BUCKET_ARN, `${BUCKET_ARN}/*`],
      },
    ]);
  });
}

describe('artifact bucket', () => {
  test('grants object reads only to its CloudFront distribution and requires TLS', () => {
    expect(releasesBucketPolicy(BUCKET_ARN, DISTRIBUTION_ARN)).toEqual({
      Version: '2012-10-17',
      Statement: [
        {
          Sid: 'AllowCloudFrontRead',
          Effect: 'Allow',
          Principal: { Service: 'cloudfront.amazonaws.com' },
          Action: 's3:GetObject',
          Resource: `${BUCKET_ARN}/*`,
          Condition: { StringEquals: { 'AWS:SourceArn': DISTRIBUTION_ARN } },
        },
        {
          Sid: 'DenyInsecureTransport',
          Effect: 'Deny',
          Principal: '*',
          Action: 's3:*',
          Resource: [BUCKET_ARN, `${BUCKET_ARN}/*`],
          Condition: { Bool: { 'aws:SecureTransport': 'false' } },
        },
      ],
    });
  });
});

const TRAIL_ARN =
  'arn:aws:cloudtrail:us-east-1:569036502058:trail/releases-s3-data-events-prod';

test('the logs bucket allows only this trail to deliver logs and requires TLS', () => {
  const logsArn = 'arn:aws:s3:::example-release-access-logs';
  expect(logsBucketPolicy(logsArn, TRAIL_ARN)).toEqual({
    Version: '2012-10-17',
    Statement: [
      {
        Sid: 'DenyInsecureTransport',
        Effect: 'Deny',
        Principal: '*',
        Action: 's3:*',
        Resource: [logsArn, `${logsArn}/*`],
        Condition: { Bool: { 'aws:SecureTransport': 'false' } },
      },
      {
        Sid: 'AllowCloudTrailAclCheck',
        Effect: 'Allow',
        Principal: { Service: 'cloudtrail.amazonaws.com' },
        Action: 's3:GetBucketAcl',
        Resource: logsArn,
        Condition: { StringEquals: { 'AWS:SourceArn': TRAIL_ARN } },
      },
      {
        Sid: 'AllowCloudTrailDelivery',
        Effect: 'Allow',
        Principal: { Service: 'cloudtrail.amazonaws.com' },
        Action: 's3:PutObject',
        Resource: `${logsArn}/cloudtrail/AWSLogs/569036502058/*`,
        Condition: {
          StringEquals: {
            'AWS:SourceArn': TRAIL_ARN,
            's3:x-amz-acl': 'bucket-owner-full-control',
          },
        },
      },
    ],
  });
});

describe('CloudTrail log delivery role', () => {
  test('trusts only the expected CloudTrail trail', () => {
    expect(cloudTrailLogsTrustPolicy(TRAIL_ARN)).toEqual({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Principal: { Service: 'cloudtrail.amazonaws.com' },
          Action: 'sts:AssumeRole',
          Condition: { StringEquals: { 'AWS:SourceArn': TRAIL_ARN } },
        },
      ],
    });
  });

  test('can create log streams and put events only in the target log group', () => {
    const groupArn =
      'arn:aws:logs:us-east-1:123456789012:log-group:/aws/cloudtrail/example';
    expect(cloudTrailLogsPolicy(groupArn)).toEqual({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Action: ['logs:CreateLogStream', 'logs:PutLogEvents'],
          Resource: `${groupArn}:*`,
        },
      ],
    });
  });
});

describe('unexpected write metric filter', () => {
  const s3Writes =
    '($.eventSource = "s3.amazonaws.com") && ' +
    '($.eventName = "PutObject" || $.eventName = "CompleteMultipartUpload" || ' +
    '$.eventName = "CopyObject" || $.eventName = "PutObjectRetention" || ' +
    '$.eventName = "DeleteObject" || $.eventName = "DeleteObjectVersion")';
  const issuer = '$.userIdentity.sessionContext.sessionIssuer.arn';

  test('matches selected S3 writes from direct identities and other roles', () => {
    const expected =
      `{ ${s3Writes} && ((${issuer} NOT EXISTS) || (` +
      `${issuer} != "arn:aws:iam::569036502058:role/releases-publish-prod" && ` +
      `${issuer} != "arn:aws:iam::569036502058:role/releases/releases-publish-prod" && ` +
      `${issuer} != "arn:aws:iam::569036502058:role/releases-cef-publish-prod" && ` +
      `${issuer} != "arn:aws:iam::569036502058:role/releases/releases-cef-publish-prod")) }`;
    expect(
      unexpectedWriteMetricFilterPattern([
        'releases-publish-prod',
        'releases-cef-publish-prod',
      ])
    ).toBe(expected);
  });

  test('matches every selected S3 write when the allowlist is empty', () => {
    expect(unexpectedWriteMetricFilterPattern([])).toBe(`{ ${s3Writes} }`);
  });
});
