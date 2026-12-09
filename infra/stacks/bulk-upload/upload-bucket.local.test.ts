import { beforeAll, describe, expect, mock, test } from 'bun:test';
import * as pulumi from '@pulumi/pulumi';

const resources: pulumi.runtime.MockResourceArgs[] = [];
const bucketArn = 'arn:aws:s3:::bulk-upload-staging-local';

beforeAll(async () => {
  pulumi.runtime.setAllConfig({ 'aws:region': 'us-east-1' });
  pulumi.runtime.setMocks(
    {
      newResource(args) {
        resources.push(args);
        return {
          id: args.inputs.bucket ?? args.name,
          state: { ...args.inputs, arn: bucketArn },
        };
      },
      call(args) {
        return args.inputs;
      },
    },
    'bulk-upload',
    'local',
    false
  );
  mock.module('../../packages/shared', () => ({
    stack: 'local',
    CLOUD_TRAIL_SNS_TOPIC_ARN: 'arn:aws:sns:us-east-1:123456789012:alerts',
  }));
  const { BulkUploadBucket } = await import('./upload-bucket');
  new BulkUploadBucket('bulk-upload-bucket', { tags: {} });
  await pulumi.runtime.waitForRPCs();
});

function resource(type: string): pulumi.runtime.MockResourceArgs {
  const matches = resources.filter((item) => item.type === type);
  expect(matches).toHaveLength(1);
  return matches[0];
}

describe('local bulk-upload bucket', () => {
  test('policy grants no principal, only the Slack import deny', () => {
    const policy = JSON.parse(
      resource('aws:s3/bucketPolicy:BucketPolicy').inputs.policy
    );
    expect(policy.Statement).toHaveLength(1);
    expect(policy.Statement[0]).toMatchObject({
      Sid: 'RequireImmutableSlackImports',
      Effect: 'Deny',
    });
    expect(
      policy.Statement.filter(
        (statement: { Effect: string }) => statement.Effect === 'Allow'
      )
    ).toEqual([]);
  });

  test('public access is blocked', () => {
    expect(
      resource('aws:s3/bucketPublicAccessBlock:BucketPublicAccessBlock').inputs
    ).toMatchObject({
      blockPublicAcls: true,
      blockPublicPolicy: true,
      ignorePublicAcls: true,
      restrictPublicBuckets: true,
    });
  });
});
