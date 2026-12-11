import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import type * as tls from '@pulumi/tls';
import {
  BASE_DOMAIN,
  FILE_HOST_RESPONSE_FUNCTION,
  MACRO_SUBDOMAIN_CERT,
  stack,
} from '../../packages/shared';

// cloudfront distribution in front of attachment bucket. needed so we can set custom Cross-Origin-Resource-Policy
// header on bucket items so we can display images inline in emails

export const tags = {
  environment: stack,
  tech_lead: 'evan',
  project: 'email-service',
};

const BASE_NAME = 'cf-dist-email';

export const getCloudfrontDistribution = ({
  bucket,
  keyPair,
}: {
  bucket: aws.s3.Bucket;
  keyPair: tls.PrivateKey;
}) => {
  /* KEY PAIR GENERATION INFO
   *
   * Manual key pair generation
   * private key: openssl genrsa -traditional -out private.key 2048
   * public key : openssl rsa -in private.key -pubout -out public.key
   *
   *
   * Automatic rotation with pulumi
   * pulumi up --replace urn:pulumi:dev::link-sharing::tls:index/privateKey:PrivateKey::{tls private key resource name}
   */

  const cloudFrontPublicKey = new aws.cloudfront.PublicKey(
    `${BASE_NAME}-public-key-${stack}`,
    {
      encodedKey: keyPair.publicKeyPem,
    }
  );

  const cloudFrontKeyGroup = new aws.cloudfront.KeyGroup(
    `${BASE_NAME}-key-group-${stack}`,
    {
      items: [cloudFrontPublicKey.id],
    }
  );

  const responseHeadersPolicy = new aws.cloudfront.ResponseHeadersPolicy(
    `${BASE_NAME}-response-headers-policy-${stack}`,
    {
      name: `${BASE_NAME}-response-headers-policy-${stack}`,
      // Signed URLs are bearer credentials with no cookies, so a wildcard
      // origin answers web fetches without keying the cache on Origin.
      corsConfig: {
        accessControlAllowOrigins: { items: ['*'] },
        accessControlAllowHeaders: { items: ['*'] },
        accessControlAllowMethods: { items: ['GET', 'HEAD', 'OPTIONS'] },
        accessControlMaxAgeSec: 3000,
        accessControlAllowCredentials: false,
        originOverride: true,
      },
      customHeadersConfig: {
        items: [
          {
            header: 'Cross-Origin-Resource-Policy',
            value: 'cross-origin',
            override: true,
          },
        ],
      },
    }
  );

  const responseHeadersPolicyId = responseHeadersPolicy.id;

  // A sender chooses each attachment's content type: only passive media
  // opens inline. Inline images in mail load through <img>, which ignores
  // what this sets.
  const fileResponse = new aws.cloudfront.Function(
    `${BASE_NAME}-file-response-${stack}`,
    {
      name: `email-attachments-file-response-${stack}`,
      runtime: 'cloudfront-js-2.0',
      code: FILE_HOST_RESPONSE_FUNCTION,
      publish: true,
    }
  );

  const originAccessControl = new aws.cloudfront.OriginAccessControl(
    `cf-dist-s3-origin-access-control-${stack}`,
    {
      originAccessControlOriginType: 's3',
      signingBehavior: 'always',
      signingProtocol: 'sigv4',
    }
  );

  // Doing this manually because for some reason bucket.bucketRegionalDomainName is not adding the region specifier
  // Apparently this is prevents redirects but the pulumi linked AWS forum post is not available
  const bucketRegionalDomainName = pulumi.interpolate`${bucket.bucket}.s3.${bucket.region}.amazonaws.com`;

  // Serve signed attachment URLs under *.macro.com (matching link-sharing's
  // location[-dev].macro.com) so Tauri's native HTTP client can fetch them
  // under its existing https://*.macro.com capability scope.
  const subdomain = `email-attachments${stack === 'prod' ? '' : `-${stack}`}`;
  const alias = `${subdomain}.${BASE_DOMAIN}`;
  const distribution = new aws.cloudfront.Distribution(
    `${BASE_NAME}-distribution-${stack}`,
    {
      comment: `(${stack}) S3 signed URL distribution for email attachments`,
      aliases: [alias],
      viewerCertificate: {
        cloudfrontDefaultCertificate: false,
        acmCertificateArn: MACRO_SUBDOMAIN_CERT,
        sslSupportMethod: 'sni-only',
        minimumProtocolVersion: 'TLSv1.2_2021',
      },
      loggingConfig:
        stack === 'prod'
          ? {
              bucket: 'macro-cloudfront-logging.s3.amazonaws.com',
              includeCookies: false,
              prefix: `email-attachments-${stack}`,
            }
          : undefined,
      defaultCacheBehavior: {
        allowedMethods: ['GET', 'HEAD', 'OPTIONS'],
        cachedMethods: ['GET', 'HEAD', 'OPTIONS'],
        compress: true,
        targetOriginId: bucket.id,
        viewerProtocolPolicy: 'https-only',
        trustedKeyGroups: [cloudFrontKeyGroup.id],
        responseHeadersPolicyId,
        functionAssociations: [
          { eventType: 'viewer-response', functionArn: fileResponse.arn },
        ],
        forwardedValues: {
          queryString: false,
          cookies: {
            forward: 'none',
          },
        },
      },
      enabled: true,
      origins: [
        {
          domainName: bucketRegionalDomainName,
          originId: bucket.id,
          originAccessControlId: originAccessControl.id,
        },
      ],
      restrictions: {
        geoRestriction: {
          restrictionType: 'none',
        },
      },
      httpVersion: 'http2and3',
      tags,
    }
  );

  const zone = aws.route53.getZoneOutput({ name: BASE_DOMAIN });
  new aws.route53.Record(`${BASE_NAME}-dns-record-${stack}`, {
    name: subdomain,
    zoneId: zone.zoneId,
    type: 'A',
    aliases: [
      {
        name: distribution.domainName,
        zoneId: distribution.hostedZoneId,
        evaluateTargetHealth: false,
      },
    ],
  });

  return {
    distribution,
    domain: `https://${alias}`,
    publicKey: cloudFrontPublicKey,
  };
};

export const cloudfrontPrivateKeySecret = ({
  secretName,
  keyPair,
}: {
  secretName: string;
  keyPair: tls.PrivateKey;
}) => {
  const privateKeySecret = new aws.secretsmanager.Secret(
    `${BASE_NAME}-private-key-secret-${stack}`,
    {
      name: secretName,
      tags,
    }
  );

  new aws.secretsmanager.SecretVersion(
    `${BASE_NAME}-private-key-secret-version-${stack}`,
    {
      secretId: privateKeySecret.id,
      secretString: keyPair.privateKeyPem,
    }
  );

  return privateKeySecret;
};
