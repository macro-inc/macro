import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import * as aws from '@pulumi/aws';
import * as awsx from '@pulumi/awsx';
import * as pulumi from '@pulumi/pulumi';
import * as random from '@pulumi/random';
import { parse } from 'smol-toml';
import { effectiveDockerfile } from '../../packages/service/src/prebuilt-dockerfile';
import { alerts } from './alerts';

const stack = pulumi.getStack();
if (stack !== 'dev' && stack !== 'prod' && stack !== 'restore') {
  throw new Error('Only dev, prod, and restore stacks are supported');
}
const config = new pulumi.Config();
// The drill forces a 503 to prove the health and 5xx alarms fire. Never leave it on.
const drill503 = config.getBoolean('drill503') ?? false;
if (drill503 && stack !== 'dev') {
  throw new Error('drill503 is supported only on dev');
}
const vpcId = config.require('vpcId');
const publicSubnetIds = config.requireObject<string[]>('publicSubnetIds');
const privateSubnetIds = config.requireObject<string[]>('privateSubnetIds');
if (publicSubnetIds.length < 2 || privateSubnetIds.length < 2) {
  throw new Error('At least two public and two private subnets are required');
}
const host = config.require('publicHost');
const publicUrl = `https://${host}`;
// A previous public host that keeps serving next to `host`, for vendors that
// only know its callback. legacyCallbackApps keep sending that callback.
const legacyHost = config.get('legacyHost');
const legacyCallbackApps =
  config.getObject<string[]>('legacyCallbackApps') ?? [];
if (legacyCallbackApps.length > 0 && !legacyHost) {
  throw new Error('legacyCallbackApps requires legacyHost');
}
const tags = { project: 'macro-connect', environment: stack };
const name = `macro-connect-${stack}`;
const zoneId = 'Z0766278GIHB3CVV9CIL';
const vpc = aws.ec2.getVpcOutput({ id: vpcId });

// Pending apps this stack serves as live, so a real consent runs on dev
// before an app goes live everywhere. Dev only; the API refuses any id that
// isn't a pending app.
const previewApps = config.getObject<string[]>('previewApps') ?? [];

// Keep own-app credentials in encrypted stack config and include only apps
// this stack serves.
const registry = resolve(__dirname, '../../../crates/connect_registry/apps');
const liveOwnApps = readdirSync(registry).filter((id) => {
  const app = parse(readFileSync(join(registry, id, 'app.toml'), 'utf8'));
  return (
    (app.status === 'live' || previewApps.includes(id)) &&
    (app.client_registration === 'own_app' || app.api !== undefined)
  );
});
type OwnAppClient = { clientId: string; clientSecret: string };
// `retired`: the app's earlier clients, whose grants refresh with them until
// their users consent again on the current one (Google refuses a refresh
// token sent with another client's credentials).
type OwnAppCredentials = Record<
  string,
  OwnAppClient & { retired?: OwnAppClient[] }
>;
const ownAppCredentials =
  config.getSecretObject<OwnAppCredentials>('ownAppCredentials');
// Customers the API seeds at startup (name, key, redirect origins). Keys are
// minted offline as ck_<uuid>_<43 base64url chars>; the API stores only a hash.
const customers =
  config.getSecretObject<{ name: string; key: string; origins: string[] }[]>(
    'customers'
  );
// sha256 hex of each operator key (`cop_...`), for /v1/operator/*. The keys
// themselves are held by the operator, never here; unset turns the API off.
const operatorKeyHashes = config.getSecretObject<string[]>('operatorKeyHashes');
// Base32 TOTP secret: the second factor on /admin and /v1/operator/*. Unset
// turns both off: neither admin interface runs on one factor.
const adminTotpSecret = config.getSecret('adminTotpSecret');
// How many companies may sign themselves up in 24 hours (/signup,
// /v1/signup). Unset keeps signup closed: who gets Connect on prod is an
// operator's decision.
const signupDailyLimit = config.getNumber('signupDailyLimit');
// The other stack that uses this one's vendor apps where a revoke ends the
// vendor user's whole grant (registry `revokes = "grant"`). Dev shares
// Google's project and Slack's and Meta's apps with prod and can't see prod's
// connections, so dev never sends those revokes (docs/catalog.md).
const wholeGrantsSharedWith = config.get('wholeGrantsSharedWith');
if (stack !== 'restore' && liveOwnApps.length > 0 && !ownAppCredentials) {
  throw new Error(
    'Live own-app entries require encrypted ownAppCredentials config'
  );
}
const ownAppSecrets = pulumi
  .all([
    ownAppCredentials ?? pulumi.output({} as OwnAppCredentials),
    pulumi.output(liveOwnApps),
  ])
  .apply(([credentials, ids]) => {
    const result: Record<string, string> = {};
    const byApp: Record<
      string,
      {
        client_id: string;
        client_secret: string;
        retired?: { client_id: string; client_secret: string }[];
      }
    > = {};
    for (const id of ids) {
      // The API won't start without a client for every live own app. The
      // restored copy gets placeholders: it has its own grant key, can't use a
      // prod grant, and has no business holding the vendors' real secrets.
      const client =
        stack === 'restore'
          ? { clientId: 'restore-rehearsal', clientSecret: 'restore-rehearsal' }
          : credentials[id];
      if (!client?.clientId || !client.clientSecret) {
        throw new Error(`Missing own-app credentials for ${id}`);
      }
      const prefix = id.toUpperCase();
      result[`${prefix}_CLIENT_ID`] = client.clientId;
      result[`${prefix}_CLIENT_SECRET`] = client.clientSecret;
      const retired =
        stack === 'restore' ? [] : (credentials[id]?.retired ?? []);
      if (retired.length > 0) {
        result[`${prefix}_RETIRED_CLIENTS`] = JSON.stringify(
          retired.map((old) => ({
            id: old.clientId,
            secret: old.clientSecret,
          }))
        );
      }
      byApp[id] = {
        client_id: client.clientId,
        client_secret: client.clientSecret,
      };
      if (retired.length > 0) {
        byApp[id].retired = retired.map((old) => ({
          client_id: old.clientId,
          client_secret: old.clientSecret,
        }));
      }
    }
    // The same credentials as one JSON value, which the service reads once it
    // loads config through Macro's platform crates. The per-app keys above stay
    // for images that read them (rollback, restore of an older image).
    result.CONNECT_OWN_APP_CREDENTIALS = JSON.stringify(byApp);
    return result;
  });

// The rehearsal runs the exact image prod serves, without building or storing one.
const imageUri = (() => {
  if (stack === 'restore') return config.require('restoreImage');
  const repository = new aws.ecr.Repository(`${name}-repo`, {
    name,
    imageScanningConfiguration: { scanOnPush: true },
    tags,
  });
  const root = '../../..';
  const dockerfile = effectiveDockerfile('docker/Dockerfile');
  const image = new awsx.ecr.Image(`${name}-image`, {
    repositoryUrl: repository.repositoryUrl,
    // awsx names its build resource after a hash of the build context and
    // Dockerfile it was first given. Keeping that name keeps the resource,
    // whose replacement would delete the image the running tasks pull.
    imageName: `${createHash('sha1')
      .update(`..;dockerfile=../services/connect_api/Dockerfile${stack}`)
      .digest('hex')
      .slice(0, 8)}-container`,
    context: root,
    dockerfile: `${root}/${dockerfile}`,
    args: { SERVICE_NAME: 'connect_api' },
    platform: 'linux/amd64',
  });
  return image.imageUri;
})();
const cluster = new aws.ecs.Cluster(`${name}-cluster`, { tags });
const logs = new aws.cloudwatch.LogGroup(`${name}-logs`, {
  name: `/ecs/${name}`,
  retentionInDays: stack === 'prod' ? 30 : 7,
  tags,
});

const assumeTask = JSON.stringify({
  Version: '2012-10-17',
  Statement: [
    {
      Effect: 'Allow',
      Principal: { Service: 'ecs-tasks.amazonaws.com' },
      Action: 'sts:AssumeRole',
    },
  ],
});
const taskRole = new aws.iam.Role(`${name}-task-role`, {
  assumeRolePolicy: assumeTask,
  tags,
});
const executionRole = new aws.iam.Role(`${name}-execution-role`, {
  assumeRolePolicy: assumeTask,
  tags,
});
new aws.iam.RolePolicyAttachment(`${name}-execution-base`, {
  role: executionRole.name,
  policyArn:
    'arn:aws:iam::aws:policy/service-role/AmazonECSTaskExecutionRolePolicy',
});

const account = aws.getCallerIdentityOutput();
const grantKey = new aws.kms.Key(
  `${name}-grants`,
  {
    description: 'Macro Connect grant envelope key',
    enableKeyRotation: true,
    // A separate scratch key cannot decrypt or refresh prod grants; refreshing
    // a prod token here would break prod. Delete this key promptly after the drill.
    deletionWindowInDays: stack === 'restore' ? 7 : 30,
    tags,
    policy: pulumi.jsonStringify({
      Version: '2012-10-17',
      Statement: [
        {
          Sid: 'Administration',
          Effect: 'Allow',
          Principal: {
            AWS: pulumi.interpolate`arn:aws:iam::${account.accountId}:root`,
          },
          Action: [
            'kms:Create*',
            'kms:Describe*',
            'kms:Enable*',
            'kms:List*',
            'kms:Put*',
            'kms:Update*',
            'kms:Revoke*',
            'kms:Disable*',
            'kms:Get*',
            'kms:Delete*',
            'kms:TagResource',
            'kms:UntagResource',
            'kms:ScheduleKeyDeletion',
            'kms:CancelKeyDeletion',
          ],
          Resource: '*',
        },
        {
          Sid: 'TaskCryptography',
          Effect: 'Allow',
          Principal: { AWS: taskRole.arn },
          Action: ['kms:Encrypt', 'kms:Decrypt', 'kms:GenerateDataKey'],
          Resource: '*',
        },
      ],
    }),
  },
  { protect: stack === 'prod' }
);
new aws.iam.RolePolicy(`${name}-task-kms`, {
  role: taskRole.name,
  policy: pulumi.jsonStringify({
    Version: '2012-10-17',
    Statement: [
      {
        Effect: 'Allow',
        Action: ['kms:Encrypt', 'kms:Decrypt', 'kms:GenerateDataKey'],
        Resource: grantKey.arn,
      },
    ],
  }),
});
new aws.iam.RolePolicy(`${name}-task-ses`, {
  role: taskRole.name,
  policy: pulumi.jsonStringify({
    Version: '2012-10-17',
    Statement: [
      {
        Effect: 'Allow',
        Action: 'ses:SendEmail',
        Resource: pulumi.interpolate`arn:aws:ses:us-east-1:${account.accountId}:identity/macro.com`,
        Condition: {
          StringEquals: { 'ses:FromAddress': 'connect@macro.com' },
        },
      },
    ],
  }),
});

const albSg = new aws.ec2.SecurityGroup(`${name}-alb-sg`, {
  vpcId: vpc.id,
  egress: [],
  tags,
});
const taskSg = new aws.ec2.SecurityGroup(`${name}-task-sg`, {
  vpcId: vpc.id,
  egress: [],
  tags,
});
const dbSg = new aws.ec2.SecurityGroup(`${name}-db-sg`, {
  vpcId: vpc.id,
  egress: [],
  tags,
});
for (const port of [80, 443]) {
  new aws.vpc.SecurityGroupIngressRule(`${name}-alb-${port}`, {
    securityGroupId: albSg.id,
    ipProtocol: 'tcp',
    fromPort: port,
    toPort: port,
    cidrIpv4: '0.0.0.0/0',
    tags,
  });
}
new aws.vpc.SecurityGroupEgressRule(`${name}-alb-to-task`, {
  securityGroupId: albSg.id,
  ipProtocol: 'tcp',
  fromPort: 8080,
  toPort: 8080,
  referencedSecurityGroupId: taskSg.id,
  tags,
});
new aws.vpc.SecurityGroupIngressRule(`${name}-task-from-alb`, {
  securityGroupId: taskSg.id,
  ipProtocol: 'tcp',
  fromPort: 8080,
  toPort: 8080,
  referencedSecurityGroupId: albSg.id,
  tags,
});
new aws.vpc.SecurityGroupEgressRule(`${name}-task-out`, {
  securityGroupId: taskSg.id,
  ipProtocol: '-1',
  cidrIpv4: '0.0.0.0/0',
  tags,
});
new aws.vpc.SecurityGroupIngressRule(`${name}-db-from-task`, {
  securityGroupId: dbSg.id,
  ipProtocol: 'tcp',
  fromPort: 5432,
  toPort: 5432,
  referencedSecurityGroupId: taskSg.id,
  tags,
});

const dbSubnets = new aws.rds.SubnetGroup(`${name}-db-subnets`, {
  subnetIds: privateSubnetIds,
  tags,
});
// Dev and prod use a Pulumi-owned password: an RDS-managed one rotates weekly
// behind the DATABASE_URL baked into the runtime secret.
// A snapshot keeps its master password; restore uses the copied secret instead.
const dbPassword =
  stack === 'restore'
    ? config.requireSecret('restoreDbPassword')
    : new random.RandomPassword(`${name}-db-password`, {
        length: 40,
        special: false,
      }).result;
const database = new aws.rds.Instance(
  `${name}-db`,
  {
    identifier: `${name}-db`,
    engine: 'postgres',
    engineVersion: '17',
    // Match prod's instance size so the restore exercises its production shape.
    instanceClass:
      stack === 'prod' || stack === 'restore' ? 'db.t4g.small' : 'db.t4g.micro',
    allocatedStorage: 20,
    storageType: 'gp3',
    storageEncrypted: true,
    dbName: 'macro_connect',
    username: 'connect_api',
    password: stack === 'restore' ? undefined : dbPassword,
    // The scratch database comes from prod's newest automated snapshot.
    snapshotIdentifier:
      stack === 'restore' ? config.require('restoreSnapshot') : undefined,
    dbSubnetGroupName: dbSubnets.name,
    vpcSecurityGroupIds: [dbSg.id],
    publiclyAccessible: false,
    // A standby in a second zone takes over in a minute or two when the
    // primary's zone or host fails; without it prod is down until a restore.
    multiAz: stack === 'prod',
    applyImmediately: true,
    // Scratch snapshots would outlive the rehearsal, so retain no new backups.
    backupRetentionPeriod: stack === 'restore' ? 0 : stack === 'prod' ? 14 : 7,
    deletionProtection: stack === 'prod',
    skipFinalSnapshot: stack !== 'prod',
    finalSnapshotIdentifier: stack === 'prod' ? `${name}-db-final` : undefined,
    tags,
  },
  { protect: stack === 'prod' }
);
const databaseUrl = pulumi.secret(
  pulumi
    .all([database.address, dbPassword])
    .apply(
      ([address, password]) =>
        `postgresql://connect_api:${encodeURIComponent(password)}@${address}:5432/macro_connect`
    )
);
const runtimeSecret = new aws.secretsmanager.Secret(`${name}-runtime`, {
  name: `${name}-runtime`,
  tags,
});
const runtimeSecretVersion = new aws.secretsmanager.SecretVersion(
  `${name}-runtime-version`,
  {
    secretId: runtimeSecret.id,
    secretString: pulumi.secret(
      pulumi
        .all([
          databaseUrl,
          grantKey.keyId,
          ownAppSecrets,
          customers ?? pulumi.output([]),
          operatorKeyHashes ?? pulumi.output([] as string[]),
          adminTotpSecret ?? pulumi.output(''),
        ])
        .apply(
          ([
            url,
            keyId,
            ownApps,
            seeded,
            operatorHashes,
            adminTotp,
          ]) =>
            JSON.stringify({
              DATABASE_URL: url,
              CONNECT_KMS_KEY_ID: keyId,
              CONNECT_PUBLIC_URL: publicUrl,
              ...(legacyHost && {
                CONNECT_LEGACY_PUBLIC_URL: `https://${legacyHost}`,
                CONNECT_LEGACY_CALLBACK_APPS: legacyCallbackApps.join(','),
              }),
              CONNECT_CUSTOMERS: JSON.stringify(seeded),
              ...(operatorHashes.length > 0 && {
                CONNECT_OPERATOR_KEY_HASHES: operatorHashes.join(','),
              }),
              ...(adminTotp && { CONNECT_ADMIN_TOTP_SECRET: adminTotp }),
              ...(signupDailyLimit && {
                CONNECT_SIGNUP_DAILY_LIMIT: String(signupDailyLimit),
              }),
              ...(wholeGrantsSharedWith && {
                CONNECT_WHOLE_GRANTS_SHARED_WITH: wholeGrantsSharedWith,
              }),
              ...(previewApps.length > 0 && {
                CONNECT_PREVIEW_APPS: previewApps.join(','),
              }),
              CONNECT_ADMIN_EMAIL_FROM: 'connect@macro.com',
              ...ownApps,
            })
        )
    ),
  }
);
new aws.iam.RolePolicy(`${name}-execution-secret`, {
  role: executionRole.name,
  policy: pulumi.jsonStringify({
    Version: '2012-10-17',
    Statement: [
      {
        Effect: 'Allow',
        Action: 'secretsmanager:GetSecretValue',
        Resource: runtimeSecret.arn,
      },
    ],
  }),
});

const certificate = new aws.acm.Certificate(`${name}-cert`, {
  domainName: host,
  subjectAlternativeNames: legacyHost ? [legacyHost] : undefined,
  validationMethod: 'DNS',
  tags,
});
// While legacyHost is set, the original resource names stay on it: moving them
// to `host` would create its records under names the old records still hold.
const dnsValidation = certificate.domainValidationOptions.apply((options) => {
  if (options.length !== (legacyHost ? 2 : 1))
    throw new Error('Expected one DNS validation record per host');
  return options.map(
    (option) =>
      new aws.route53.Record(
        option.domainName === (legacyHost ?? host)
          ? `${name}-cert-dns`
          : `${name}-cert-dns-${option.domainName}`,
        {
          zoneId,
          name: option.resourceRecordName,
          type: option.resourceRecordType,
          records: [option.resourceRecordValue],
          ttl: 60,
        }
      )
  );
});
const certificateValidation = new aws.acm.CertificateValidation(
  `${name}-cert-valid`,
  {
    certificateArn: certificate.arn,
    validationRecordFqdns: dnsValidation.apply((records) =>
      records.map((record) => record.fqdn)
    ),
  }
);
const alb = new aws.lb.LoadBalancer(`${name}-alb`, {
  // Load balancer names are limited to 32 characters; restore's autoname is 33.
  namePrefix: stack === 'restore' ? 'rest-' : undefined,
  loadBalancerType: 'application',
  internal: false,
  subnets: publicSubnetIds,
  securityGroups: [albSg.id],
  // Above the gateway's 300 s vendor read timeout (outbound/mcp.rs), so a slow
  // tool call or a quiet SSE stream ends at Connect, not as the ALB's 504.
  idleTimeout: 360,
  enableDeletionProtection: stack === 'prod',
  tags,
});
const target = new aws.lb.TargetGroup(`${name}-target`, {
  // Target group names are limited to 32 characters; prod and restore need short prefixes.
  namePrefix:
    stack === 'prod' ? 'prod-' : stack === 'restore' ? 'rest-' : undefined,
  port: 8080,
  protocol: 'HTTP',
  targetType: 'ip',
  vpcId: vpc.id,
  healthCheck: { path: '/health', protocol: 'HTTP', matcher: '200' },
  tags,
});
new aws.lb.Listener(`${name}-http`, {
  loadBalancerArn: alb.arn,
  port: 80,
  protocol: 'HTTP',
  defaultActions: [
    {
      type: 'redirect',
      redirect: {
        port: '443',
        protocol: 'HTTPS',
        statusCode: 'HTTP_301',
      },
    },
  ],
  tags,
});
const https = new aws.lb.Listener(`${name}-https`, {
  loadBalancerArn: alb.arn,
  port: 443,
  protocol: 'HTTPS',
  certificateArn: certificateValidation.certificateArn,
  sslPolicy: 'ELBSecurityPolicy-TLS13-1-2-2021-06',
  defaultActions: drill503
    ? [
        {
          type: 'fixed-response',
          fixedResponse: {
            contentType: 'text/plain',
            messageBody: 'alarm drill',
            statusCode: '503',
          },
        },
      ]
    : [{ type: 'forward', targetGroupArn: target.arn }],
  tags,
});
for (const [resource, record] of [
  [`${name}-alias`, legacyHost ?? host],
  ...(legacyHost ? [[`${name}-host-alias`, host]] : []),
]) {
  new aws.route53.Record(resource, {
    zoneId,
    name: record,
    type: 'A',
    aliases: [
      { name: alb.dnsName, zoneId: alb.zoneId, evaluateTargetHealth: true },
    ],
  });
}

// Prod keeps two tasks so one crash or deploy isn't an outage. Each task
// holds up to 32 database connections (POOL_SIZE in main.rs): 4 x 32 stays
// under prod's db.t4g.small limit of about 190, and 2 x 32 under dev's micro.
const minTasks = stack === 'prod' ? 2 : 1;
const maxTasks = stack === 'prod' ? 4 : stack === 'restore' ? 1 : 2;
const task = new aws.ecs.TaskDefinition(`${name}-task`, {
  family: name,
  cpu: '512',
  memory: '1024',
  networkMode: 'awsvpc',
  requiresCompatibilities: ['FARGATE'],
  taskRoleArn: taskRole.arn,
  executionRoleArn: executionRole.arn,
  containerDefinitions: pulumi.jsonStringify([
    {
      name: 'connect_api',
      image: imageUri,
      essential: true,
      // Time to drain in-flight calls after SIGTERM before ECS kills the task.
      stopTimeout: 60,
      // Macro's image runs as root; keep Connect's unprivileged user.
      user: '10001:10001',
      // For macro_entrypoint, once the service sets up telemetry through
      // Macro's platform crates (today's binary ignores ENVIRONMENT). There is
      // no trace collector beside the task, so tracing stays off rather than
      // failing to export.
      environment: [
        { name: 'ENVIRONMENT', value: stack === 'dev' ? 'dev' : 'prod' },
        { name: 'OTEL_TRACES_SAMPLER', value: 'always_off' },
      ],
      portMappings: [{ containerPort: 8080, protocol: 'tcp' }],
      secrets: [
        {
          name: 'APP_SECRETS_JSON',
          valueFrom: pulumi.interpolate`${runtimeSecret.arn}:::${runtimeSecretVersion.versionId}`,
        },
      ],
      logConfiguration: {
        logDriver: 'awslogs',
        options: {
          'awslogs-group': logs.name,
          'awslogs-region': aws.config.region ?? 'us-east-1',
          'awslogs-stream-prefix': 'connect_api',
        },
      },
    },
  ]),
  tags,
});
const service = new aws.ecs.Service(
  `${name}-service`,
  {
    cluster: cluster.arn,
    taskDefinition: task.arn,
    desiredCount: minTasks,
    launchType: 'FARGATE',
    deploymentCircuitBreaker: { enable: true, rollback: true },
    networkConfiguration: {
      subnets: privateSubnetIds,
      securityGroups: [taskSg.id],
      assignPublicIp: false,
    },
    loadBalancers: [
      {
        targetGroupArn: target.arn,
        containerName: 'connect_api',
        containerPort: 8080,
      },
    ],
    tags,
  },
  // Autoscaling owns the count on dev and prod; restore stays at one task.
  { dependsOn: [https, runtimeSecretVersion], ignoreChanges: ['desiredCount'] }
);
// The scratch service needs one task and no autoscaling resources.
if (stack !== 'restore') {
  const scaling = new aws.appautoscaling.Target(`${name}-scaling`, {
    serviceNamespace: 'ecs',
    scalableDimension: 'ecs:service:DesiredCount',
    resourceId: pulumi.interpolate`service/${cluster.name}/${service.name}`,
    minCapacity: minTasks,
    maxCapacity: maxTasks,
    tags,
  });
  new aws.appautoscaling.Policy(`${name}-cpu`, {
    policyType: 'TargetTrackingScaling',
    serviceNamespace: scaling.serviceNamespace,
    scalableDimension: scaling.scalableDimension,
    resourceId: scaling.resourceId,
    targetTrackingScalingPolicyConfiguration: {
      predefinedMetricSpecification: {
        predefinedMetricType: 'ECSServiceAverageCPUUtilization',
      },
      targetValue: 60,
      scaleOutCooldown: 60,
      scaleInCooldown: 300,
    },
  });
}

// GitHub Actions deploys this stack from main (.github/workflows/deploy.yml).
// It can roll out code, config, the stack's own task policies, its own alarms,
// and settings on its ALB, database, and autoscaling. Creating or deleting
// those (alarms aside), network, DNS, certificates, and keys are read only
// here, so such a change fails the deploy; apply it by hand
// (docs/runbooks/prod.md). The name sits outside `${name}-*`, so this role
// can't rewrite its own policy.
// Restore is run by hand and must not have a CI deploy role.
if (stack !== 'restore') {
  const ciRole = new aws.iam.Role(`${name}-ci`, {
    name: `macro-connect-ci-${stack}`,
    assumeRolePolicy: pulumi.jsonStringify({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Principal: {
            Federated: pulumi.interpolate`arn:aws:iam::${account.accountId}:oidc-provider/token.actions.githubusercontent.com`,
          },
          Action: 'sts:AssumeRoleWithWebIdentity',
          Condition: {
            StringEquals: {
              'token.actions.githubusercontent.com:aud': 'sts.amazonaws.com',
              'token.actions.githubusercontent.com:sub':
                'repo:macro-inc@65687018/macro-connect@1443578430:ref:refs/heads/main',
            },
          },
        },
      ],
    }),
    tags,
  });
  const awsArn = (service: string, resource: pulumi.Input<string>) =>
    pulumi.interpolate`arn:aws:${service}:us-east-1:${account.accountId}:${resource}`;
  new aws.iam.RolePolicy(`${name}-ci-deploy`, {
    role: ciRole.name,
    policy: pulumi.jsonStringify({
      Version: '2012-10-17',
      Statement: [
        {
          Effect: 'Allow',
          Action: [
            'acm:DescribeCertificate',
            'acm:GetCertificate',
            'acm:ListTagsForCertificate',
            'cloudwatch:DescribeAlarms',
            'cloudwatch:ListTagsForResource',
            'ec2:Describe*',
            'ecr:GetAuthorizationToken',
            'ecs:Describe*',
            'ecs:List*',
            'elasticloadbalancing:Describe*',
            'iam:Get*',
            'iam:List*',
            'kms:Describe*',
            'kms:GetKeyPolicy',
            'kms:GetKeyRotationStatus',
            'kms:ListAliases',
            'kms:ListResourceTags',
            'logs:Describe*',
            'logs:ListTagsForResource',
            'logs:ListTagsLogGroup',
            'rds:Describe*',
            'rds:ListTagsForResource',
            'route53:Get*',
            'route53:List*',
            // Register has no resource-level scope.
            'ecs:RegisterTaskDefinition',
            'ecs:DeregisterTaskDefinition',
          ],
          Resource: '*',
        },
        {
          Effect: 'Allow',
          Action: 'ecr:*',
          Resource: awsArn('ecr', `repository/${name}*`),
        },
        {
          Effect: 'Allow',
          Action: [
            'ecs:CreateService',
            'ecs:UpdateService',
            'ecs:DeleteService',
            'ecs:TagResource',
            'ecs:UntagResource',
          ],
          Resource: [
            awsArn('ecs', `service/${name}-cluster-*/*`),
            awsArn('ecs', `task-definition/${name}*:*`),
          ],
        },
        {
          Effect: 'Allow',
          Action: [
            'secretsmanager:DescribeSecret',
            'secretsmanager:GetResourcePolicy',
            'secretsmanager:GetSecretValue',
            'secretsmanager:ListSecretVersionIds',
            'secretsmanager:PutSecretValue',
            'secretsmanager:UpdateSecretVersionStage',
            'secretsmanager:TagResource',
            'secretsmanager:UntagResource',
          ],
          Resource: awsArn('secretsmanager', `secret:${name}*`),
        },
        {
          Effect: 'Allow',
          Action: [
            'logs:PutRetentionPolicy',
            'logs:TagResource',
            'logs:UntagResource',
          ],
          Resource: [
            awsArn('logs', `log-group:/ecs/${name}*`),
            awsArn('logs', `log-group:/ecs/${name}*:*`),
          ],
        },
        {
          Effect: 'Allow',
          Action: [
            'iam:PassRole',
            'iam:PutRolePolicy',
            'iam:DeleteRolePolicy',
            'iam:TagRole',
            'iam:UntagRole',
          ],
          Resource: pulumi.interpolate`arn:aws:iam::${account.accountId}:role/${name}-*`,
        },
        // Settings on the stack's own ALB, target group, and listeners (idle
        // timeout, health check, TLS policy). No create or delete, and the
        // tags pin it to this stack: prod's target group name isn't `${name}-*`.
        {
          Effect: 'Allow',
          Action: [
            'elasticloadbalancing:ModifyLoadBalancerAttributes',
            'elasticloadbalancing:ModifyTargetGroup',
            'elasticloadbalancing:ModifyTargetGroupAttributes',
            'elasticloadbalancing:ModifyListener',
            'elasticloadbalancing:ModifyListenerAttributes',
            'elasticloadbalancing:AddTags',
            'elasticloadbalancing:RemoveTags',
          ],
          Resource: '*',
          Condition: {
            StringEquals: {
              'aws:ResourceTag/project': tags.project,
              'aws:ResourceTag/environment': tags.environment,
            },
          },
        },
        // Settings on the stack's own database (class, storage, multi-AZ,
        // backups). Never delete; prod's deletion protection stays in code.
        {
          Effect: 'Allow',
          Action: [
            'rds:ModifyDBInstance',
            'rds:AddTagsToResource',
            'rds:RemoveTagsFromResource',
          ],
          Resource: awsArn('rds', `db:${name}-db`),
        },
        // The service's autoscaling: bounds and the CPU policy.
        {
          Effect: 'Allow',
          Action: [
            'application-autoscaling:Describe*',
            'application-autoscaling:ListTagsForResource',
          ],
          Resource: '*',
        },
        {
          Effect: 'Allow',
          Action: [
            'application-autoscaling:RegisterScalableTarget',
            'application-autoscaling:PutScalingPolicy',
            'application-autoscaling:TagResource',
            'application-autoscaling:UntagResource',
          ],
          Resource: awsArn('application-autoscaling', 'scalable-target/*'),
        },
        // Edits to the stack's own alarms (alerts.ts names every one `${name}-*`).
        // Creating one is the same call, so a new alarm deploys too.
        {
          Effect: 'Allow',
          Action: [
            'cloudwatch:PutMetricAlarm',
            'cloudwatch:DeleteAlarms',
            'cloudwatch:TagResource',
            'cloudwatch:UntagResource',
          ],
          Resource: awsArn('cloudwatch', `alarm:${name}-*`),
        },
      ],
    }),
  });
}

// Scratch resources are short-lived, so only dev and prod retain alerting.
const alerting =
  stack === 'restore'
    ? undefined
    : alerts({
        name,
        stack,
        tags,
        host,
        albArnSuffix: alb.arnSuffix,
        targetGroupArnSuffix: target.arnSuffix,
        logGroupName: logs.name,
        email: 'connect@macro.com',
      });

export const connectUrl = publicUrl;
export const clusterArn = cluster.arn;
export const serviceArn = service.id;
export const taskDefinitionArn = task.arn;
export const alertsTopicArn = alerting?.topicArn;
export { imageUri };
export const databaseId = database.identifier;
