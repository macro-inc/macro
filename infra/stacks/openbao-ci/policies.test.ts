import { describe, expect, test } from 'bun:test';
import {
  documentStorageSigningPolicy,
  deployPolicy,
  deployTrustPolicy,
  PREVIEW_TRUST_POLICY,
  previewPolicy,
} from './policies';

const ZONE_ID = 'Z0000000000000000000';

function actions(document: { Statement: Record<string, unknown>[] }) {
  return document.Statement.flatMap((statement) =>
    statement.Effect === 'Allow' ? [statement.Action].flat() : []
  ) as string[];
}

describe('deploy roles', () => {
  test('trust only their own GitHub environment, from main', () => {
    expect(deployTrustPolicy('dev').Statement[0].Condition).toEqual({
      StringEquals: {
        'token.actions.githubusercontent.com:aud': 'sts.amazonaws.com',
        'token.actions.githubusercontent.com:repository_id': '1488978957',
        'token.actions.githubusercontent.com:ref': 'refs/heads/main',
        'token.actions.githubusercontent.com:job_workflow_ref':
          'macro-inc/macro-internal/.github/workflows/deploy-openbao.yml@refs/heads/main',
        'token.actions.githubusercontent.com:sub':
          'repo:macro-inc/macro-internal:environment:openbao-dev',
      },
    });
  });

  test('a dev deploy names nothing of prod', () => {
    const text = JSON.stringify(deployPolicy('dev', ZONE_ID));
    expect(text).not.toContain('prod');
    expect(text).not.toContain('169344408001:role');
  });

  test('hold no IAM permission but passing the Firehose role to Logs', () => {
    for (const environment of ['dev', 'prod'] as const) {
      const iam = actions(deployPolicy(environment, ZONE_ID)).filter(
        (action) => action.startsWith('iam:') || action === '*'
      );
      expect(iam).toEqual(['iam:PassRole']);
    }
  });

  test('change DNS only under their own name', () => {
    const dns = deployPolicy('prod', ZONE_ID).Statement.find(
      (statement) => statement.Sid === 'OwnDnsRecords'
    );
    expect(dns?.Condition).toMatchObject({
      'ForAllValues:StringLike': {
        'route53:ChangeResourceRecordSetsNormalizedRecordNames': [
          'openbao.macro-internal.com',
          '*.openbao.macro-internal.com',
        ],
      },
    });
  });
});

describe('preview role', () => {
  test('trusts this workflow on branches of this repository only', () => {
    expect(PREVIEW_TRUST_POLICY.Statement[0].Condition).toEqual({
      StringEquals: {
        'token.actions.githubusercontent.com:aud': 'sts.amazonaws.com',
        'token.actions.githubusercontent.com:repository_id': '1488978957',
      },
      StringLike: {
        'token.actions.githubusercontent.com:sub':
          'repo:macro-inc/macro-internal:ref:refs/heads/*',
        'token.actions.githubusercontent.com:job_workflow_ref':
          'macro-inc/macro-internal/.github/workflows/deploy-openbao.yml@refs/heads/*',
      },
    });
  });

  test('only reads, and cannot reach the OpenBao account', () => {
    const writes = actions(previewPolicy()).filter(
      (action) =>
        !/^(ec2:Describe\w+|route53:(Get|List)\w+|logs:Describe\w+|iam:(Get|List)\w+|ecr:GetAuthorizationToken)$/.test(
          action
        )
    );
    expect(writes).toEqual([]);
  });
});

describe('document storage signing policy', () => {
  test('signs ES256 only, with the passwords key of its environment only', () => {
    expect(documentStorageSigningPolicy('prod')).toEqual({
      Version: '2012-10-17',
      Statement: [
        {
          Sid: 'SignPasswordsJwts',
          Effect: 'Allow',
          Action: 'kms:Sign',
          Resource: 'arn:aws:kms:us-east-1:169344408001:key/*',
          Condition: {
            'ForAnyValue:StringEquals': {
              'kms:ResourceAliases': 'alias/passwords-jwt-prod',
            },
            StringEquals: { 'kms:SigningAlgorithm': 'ECDSA_SHA_256' },
          },
        },
        {
          Sid: 'ReadPasswordsJwtPublicKey',
          Effect: 'Allow',
          Action: ['kms:GetPublicKey', 'kms:DescribeKey'],
          Resource: 'arn:aws:kms:us-east-1:169344408001:key/*',
          Condition: {
            'ForAnyValue:StringEquals': {
              'kms:ResourceAliases': 'alias/passwords-jwt-prod',
            },
          },
        },
      ],
    });
  });
});
