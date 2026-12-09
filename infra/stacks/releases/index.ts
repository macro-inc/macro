import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import { CLOUD_TRAIL_SNS_TOPIC_ARN } from '../../packages/shared';
import {
  cefPublishPolicy,
  cefPublishTrustPolicy,
  CLOUD_TRAIL_LOG_PREFIX,
  cloudTrailLogsPolicy,
  cloudTrailLogsTrustPolicy,
  LOGS_BUCKET_NAME,
  logsBucketPolicy,
  MAIN_ACCOUNT_ID,
  REGION,
  RELEASES_BUCKET_NAME,
  RELEASES_HOSTNAME,
  releasePublishPolicy,
  releasePublishTrustPolicy,
  releasesBucketPolicy,
  ROLE_PATH,
  unexpectedWriteMetricFilterPattern,
} from './policies';

const stack = pulumi.getStack();
if (stack !== 'prod') {
  throw new Error('releases is a production-only stack');
}

const tags = {
  project: pulumi.getProject(),
  environment: stack,
  tech_lead: 'wolf',
};
const releasePublisherName = 'releases-publish-prod';
const cefPublisherName = 'releases-cef-publish-prod';
const trailName = 'releases-s3-data-events-prod';
// The delivery policies must exist before the trail can be created.
const sourceTrailArn = `arn:aws:cloudtrail:${REGION}:${MAIN_ACCOUNT_ID}:trail/${trailName}`;

const zone = aws.route53.getZoneOutput({
  name: 'macro.com',
  privateZone: false,
});
const certificate = new aws.acm.Certificate('releases-certificate', {
  domainName: RELEASES_HOSTNAME,
  validationMethod: 'DNS',
  region: REGION,
  tags,
});
const validationOption = certificate.domainValidationOptions[0];
const certificateRecord = new aws.route53.Record('releases-certificate-dns', {
  zoneId: zone.zoneId,
  name: validationOption.resourceRecordName,
  type: validationOption.resourceRecordType,
  records: [validationOption.resourceRecordValue],
  ttl: 60,
});
const validatedCertificate = new aws.acm.CertificateValidation(
  'releases-certificate-validation',
  {
    certificateArn: certificate.arn,
    validationRecordFqdns: [certificateRecord.fqdn],
    region: REGION,
  }
);

const releasesBucket = new aws.s3.Bucket(
  'releases-bucket',
  {
    bucket: RELEASES_BUCKET_NAME,
    objectLockEnabled: true,
    tags,
  },
  { protect: true }
);
new aws.s3.BucketVersioning(
  'releases-bucket-versioning',
  {
    bucket: releasesBucket.id,
    versioningConfiguration: { status: 'Enabled' },
  },
  { protect: true }
);
new aws.s3.BucketOwnershipControls('releases-bucket-ownership', {
  bucket: releasesBucket.id,
  rule: { objectOwnership: 'BucketOwnerEnforced' },
});
new aws.s3.BucketLifecycleConfiguration('releases-bucket-lifecycle', {
  bucket: releasesBucket.id,
  rules: [
    {
      id: 'abort-incomplete-uploads',
      status: 'Enabled',
      filter: { prefix: '' },
      abortIncompleteMultipartUpload: { daysAfterInitiation: 7 },
    },
  ],
});

const logsBucket = new aws.s3.Bucket('releases-logs-bucket', {
  bucket: LOGS_BUCKET_NAME,
  tags,
});
const logsOwnership = new aws.s3.BucketOwnershipControls(
  'releases-logs-bucket-ownership',
  {
    bucket: logsBucket.id,
    rule: { objectOwnership: 'BucketOwnerPreferred' },
  }
);

const publicAccessBlock = {
  blockPublicAcls: true,
  blockPublicPolicy: true,
  ignorePublicAcls: true,
  restrictPublicBuckets: true,
};
const releasesPublicAccess = new aws.s3.BucketPublicAccessBlock(
  'releases-bucket-public-access',
  { bucket: releasesBucket.id, ...publicAccessBlock }
);
const logsPublicAccess = new aws.s3.BucketPublicAccessBlock(
  'releases-logs-bucket-public-access',
  { bucket: logsBucket.id, ...publicAccessBlock }
);
const logsPolicy = new aws.s3.BucketPolicy(
  'releases-logs-bucket-policy',
  {
    bucket: logsBucket.id,
    policy: logsBucket.arn.apply((arn) =>
      JSON.stringify(logsBucketPolicy(arn, sourceTrailArn))
    ),
  },
  { dependsOn: [logsPublicAccess] }
);

for (const [name, bucket] of [
  ['releases', releasesBucket],
  ['releases-logs', logsBucket],
] as const) {
  new aws.s3.BucketServerSideEncryptionConfiguration(
    `${name}-bucket-encryption`,
    {
      bucket: bucket.id,
      rules: [
        { applyServerSideEncryptionByDefault: { sseAlgorithm: 'AES256' } },
      ],
    }
  );
}

const bucketOwnerId = aws.s3.getCanonicalUserIdOutput().id;
const logsAcl = new aws.s3.BucketAcl(
  'releases-logs-bucket-acl',
  {
    bucket: logsBucket.id,
    accessControlPolicy: {
      owner: { id: bucketOwnerId },
      grants: [
        {
          grantee: { id: bucketOwnerId, type: 'CanonicalUser' },
          permission: 'FULL_CONTROL',
        },
        {
          grantee: {
            id: 'c4c1ede66af53448b93c283ce9448c4ba468c9432aa01d700d3878632f77d2d0',
            type: 'CanonicalUser',
          },
          permission: 'FULL_CONTROL',
        },
      ],
    },
  },
  { dependsOn: [logsOwnership] }
);
new aws.s3.BucketLifecycleConfiguration('releases-logs-bucket-lifecycle', {
  bucket: logsBucket.id,
  rules: [
    {
      id: 'expire-logs-after-90-days',
      status: 'Enabled',
      filter: { prefix: 'releases/' },
      expiration: { days: 90 },
    },
    {
      id: 'expire-cloudtrail-logs-after-365-days',
      status: 'Enabled',
      filter: { prefix: `${CLOUD_TRAIL_LOG_PREFIX}/` },
      expiration: { days: 365 },
    },
  ],
});

const originAccess = new aws.cloudfront.OriginAccessControl('releases-oac', {
  name: 'releases-oac-prod',
  originAccessControlOriginType: 's3',
  signingBehavior: 'always',
  signingProtocol: 'sigv4',
});
const cachePolicy = new aws.cloudfront.CachePolicy('releases-cache-policy', {
  name: 'releases-cache-policy-prod',
  minTtl: 0,
  defaultTtl: 60,
  maxTtl: 31536000,
  parametersInCacheKeyAndForwardedToOrigin: {
    cookiesConfig: { cookieBehavior: 'none' },
    headersConfig: { headerBehavior: 'none' },
    queryStringsConfig: { queryStringBehavior: 'none' },
    enableAcceptEncodingGzip: true,
    enableAcceptEncodingBrotli: true,
  },
});
const responseHeaders = new aws.cloudfront.ResponseHeadersPolicy(
  'releases-response-headers',
  {
    name: 'releases-response-headers-prod',
    securityHeadersConfig: {
      strictTransportSecurity: {
        accessControlMaxAgeSec: 31536000,
        includeSubdomains: true,
        preload: true,
        override: true,
      },
      contentTypeOptions: { override: true },
      frameOptions: { frameOption: 'DENY', override: true },
      referrerPolicy: { referrerPolicy: 'no-referrer', override: true },
    },
  }
);

const originId = 'releases-s3';
const distribution = new aws.cloudfront.Distribution(
  'releases-distribution',
  {
    aliases: [RELEASES_HOSTNAME],
    enabled: true,
    httpVersion: 'http2and3',
    isIpv6Enabled: true,
    priceClass: 'PriceClass_All',
    origins: [
      {
        domainName: releasesBucket.bucketRegionalDomainName,
        originAccessControlId: originAccess.id,
        originId,
      },
    ],
    defaultCacheBehavior: {
      targetOriginId: originId,
      allowedMethods: ['GET', 'HEAD'],
      cachedMethods: ['GET', 'HEAD'],
      viewerProtocolPolicy: 'redirect-to-https',
      compress: true,
      cachePolicyId: cachePolicy.id,
      responseHeadersPolicyId: responseHeaders.id,
    },
    loggingConfig: {
      bucket: logsBucket.bucketDomainName,
      prefix: 'releases/',
      includeCookies: false,
    },
    viewerCertificate: {
      acmCertificateArn: validatedCertificate.certificateArn,
      sslSupportMethod: 'sni-only',
      minimumProtocolVersion: 'TLSv1.2_2021',
    },
    restrictions: { geoRestriction: { restrictionType: 'none' } },
    tags,
  },
  { dependsOn: [logsAcl] }
);

const bucketPolicy = new aws.s3.BucketPolicy(
  'releases-bucket-policy',
  {
    bucket: releasesBucket.id,
    policy: pulumi
      .all([releasesBucket.arn, distribution.arn])
      .apply(([bucketArn, distributionArn]) =>
        JSON.stringify(releasesBucketPolicy(bucketArn, distributionArn))
      ),
  },
  { dependsOn: [releasesPublicAccess] }
);

for (const type of ['A', 'AAAA'] as const) {
  new aws.route53.Record(
    `releases-dns-${type.toLowerCase()}`,
    {
      zoneId: zone.zoneId,
      name: RELEASES_HOSTNAME,
      type,
      aliases: [
        {
          name: distribution.domainName,
          zoneId: distribution.hostedZoneId,
          evaluateTargetHealth: false,
        },
      ],
    },
    { dependsOn: [bucketPolicy] }
  );
}

const releasePublisher = new aws.iam.Role(releasePublisherName, {
  name: releasePublisherName,
  path: ROLE_PATH,
  maxSessionDuration: 3600,
  assumeRolePolicy: JSON.stringify(releasePublishTrustPolicy()),
  tags,
});
const releasePermissions = new aws.iam.Policy('releases-publish-policy', {
  name: releasePublisherName,
  path: ROLE_PATH,
  tags,
  policy: pulumi
    .all([releasesBucket.arn, distribution.arn])
    .apply(([bucketArn, distributionArn]) =>
      JSON.stringify(releasePublishPolicy(bucketArn, distributionArn))
    ),
});
new aws.iam.RolePolicyAttachment('releases-publish-policy-attachment', {
  role: releasePublisher.name,
  policyArn: releasePermissions.arn,
});

const cefPublisher = new aws.iam.Role(cefPublisherName, {
  name: cefPublisherName,
  path: ROLE_PATH,
  maxSessionDuration: 3600,
  assumeRolePolicy: JSON.stringify(cefPublishTrustPolicy()),
  tags,
});
const cefPermissions = new aws.iam.Policy('releases-cef-publish-policy', {
  name: cefPublisherName,
  path: ROLE_PATH,
  tags,
  policy: releasesBucket.arn.apply((arn) =>
    JSON.stringify(cefPublishPolicy(arn))
  ),
});
new aws.iam.RolePolicyAttachment('releases-cef-publish-policy-attachment', {
  role: cefPublisher.name,
  policyArn: cefPermissions.arn,
});

const trailLogGroup = new aws.cloudwatch.LogGroup('releases-cloudtrail-logs', {
  name: '/aws/cloudtrail/releases-prod',
  retentionInDays: 90,
  tags,
});
const trailLogsRole = new aws.iam.Role('releases-cloudtrail-logs-role', {
  name: 'releases-cloudtrail-logs-prod',
  path: ROLE_PATH,
  assumeRolePolicy: JSON.stringify(cloudTrailLogsTrustPolicy(sourceTrailArn)),
  tags,
});
const trailLogsRolePolicy = new aws.iam.RolePolicy(
  'releases-cloudtrail-logs-role-policy',
  {
    name: 'deliver-cloudtrail-logs',
    role: trailLogsRole.name,
    policy: trailLogGroup.arn.apply((arn) =>
      JSON.stringify(cloudTrailLogsPolicy(arn))
    ),
  }
);
const metricNamespace = 'Macro/Releases';
const metricName = 'UnexpectedS3Writes';
const unexpectedWritesFilter = new aws.cloudwatch.LogMetricFilter(
  'releases-unexpected-s3-writes',
  {
    logGroupName: trailLogGroup.name,
    pattern: unexpectedWriteMetricFilterPattern([
      releasePublisherName,
      cefPublisherName,
    ]),
    metricTransformation: {
      namespace: metricNamespace,
      name: metricName,
      value: '1',
      defaultValue: '0',
    },
  }
);
const trail = new aws.cloudtrail.Trail(
  'releases-s3-data-events',
  {
    name: trailName,
    region: REGION,
    isMultiRegionTrail: false,
    includeGlobalServiceEvents: false,
    s3BucketName: logsBucket.bucket,
    s3KeyPrefix: CLOUD_TRAIL_LOG_PREFIX,
    cloudWatchLogsGroupArn: pulumi.interpolate`${trailLogGroup.arn}:*`,
    cloudWatchLogsRoleArn: trailLogsRole.arn,
    advancedEventSelectors: [
      {
        name: 'ReleaseBucketWrites',
        fieldSelectors: [
          { field: 'eventCategory', equals: ['Data'] },
          { field: 'resources.type', equals: ['AWS::S3::Object'] },
          { field: 'readOnly', equals: ['false'] },
          {
            field: 'resources.ARN',
            startsWiths: [pulumi.interpolate`${releasesBucket.arn}/`],
          },
        ],
      },
    ],
    tags,
  },
  { dependsOn: [logsPolicy, trailLogsRolePolicy, unexpectedWritesFilter] }
);
const unexpectedWritesAlarm = new aws.cloudwatch.MetricAlarm(
  'releases-unexpected-s3-writes-alarm',
  {
    name: 'releases-unexpected-s3-writes-prod',
    namespace: metricNamespace,
    metricName,
    comparisonOperator: 'GreaterThanOrEqualToThreshold',
    threshold: 1,
    period: 300,
    evaluationPeriods: 1,
    statistic: 'Sum',
    treatMissingData: 'notBreaching',
    alarmActions: [CLOUD_TRAIL_SNS_TOPIC_ARN],
    alarmDescription: `Unexpected write or delete on ${RELEASES_BUCKET_NAME} outside authorized publisher roles`,
    tags,
  }
);

export const bucketName = releasesBucket.bucket;
export const bucketArn = releasesBucket.arn;
export const logsBucketName = logsBucket.bucket;
export const distributionId = distribution.id;
export const distributionArn = distribution.arn;
export const distributionDomainName = distribution.domainName;
export const hostname = RELEASES_HOSTNAME;
export const releasePublishRoleArn = releasePublisher.arn;
export const cefPublishRoleArn = cefPublisher.arn;
export const releasePublishPolicyArn = releasePermissions.arn;
export const cefPublishPolicyArn = cefPermissions.arn;
export const trailArn = trail.arn;
export const unexpectedWritesAlarmArn = unexpectedWritesAlarm.arn;
