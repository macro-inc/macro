import { describe, expect, test } from 'bun:test';
import {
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
        'token.actions.githubusercontent.com:ref': 'refs/heads/main',
        'token.actions.githubusercontent.com:job_workflow_ref':
          'macro-inc/macro/.github/workflows/deploy-openbao.yml@refs/heads/main',
        'token.actions.githubusercontent.com:sub':
          'repo:macro-inc/macro:environment:openbao-dev',
      },
    });
  });

  test('a dev deploy names nothing of prod', () => {
    const text = JSON.stringify(deployPolicy('dev', ZONE_ID));
    expect(text).not.toContain('prod');
    expect(text).toContain('openbao-deploy/openbao-deploy-dev');
  });

  test('may create no IAM role and attach no managed policy', () => {
    const allowed = actions(deployPolicy('prod', ZONE_ID));
    for (const forbidden of [
      'iam:CreateRole',
      'iam:AttachRolePolicy',
      'iam:UpdateAssumeRolePolicy',
      'iam:*',
      '*',
    ]) {
      expect(allowed).not.toContain(forbidden);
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
      },
      StringLike: {
        'token.actions.githubusercontent.com:sub':
          'repo:macro-inc/macro:ref:refs/heads/*',
        'token.actions.githubusercontent.com:job_workflow_ref':
          'macro-inc/macro/.github/workflows/deploy-openbao.yml@refs/heads/*',
      },
    });
  });

  test('only reads, besides the hop into the read-only OpenBao role', () => {
    const writes = actions(previewPolicy()).filter(
      (action) =>
        !/^(ec2:Describe\w+|route53:(Get|List)\w+|logs:Describe\w+|iam:(Get|List)\w+|ecr:GetAuthorizationToken)$/.test(
          action
        )
    );
    expect(writes).toEqual(['sts:AssumeRole']);
  });
});
