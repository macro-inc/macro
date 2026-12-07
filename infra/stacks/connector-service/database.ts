// The connector's own Postgres, in its VPC's private subnets. Not the shared
// `Database` component: that one uses the default key, skips the final
// snapshot and admits all of 10.0.0.0/16. The same size and protections in
// dev and prod.
import * as aws from '@pulumi/aws';
import * as pulumi from '@pulumi/pulumi';
import * as random from '@pulumi/random';
import { stack } from '../../packages/shared';

export const POSTGRES_PORT = 5432;
/** The major version; RDS applies minor upgrades in the maintenance window. */
export const ENGINE_VERSION = '16';
export const PARAMETER_GROUP_FAMILY = 'postgres16';
/** One class for both stacks (Graviton, 2 vCPU, 4 GiB). */
export const INSTANCE_CLASS = 'db.t4g.medium';
export const ALLOCATED_STORAGE_GB = 20;
export const MAX_ALLOCATED_STORAGE_GB = 200;
/** Automated backups and point-in-time recovery. */
export const BACKUP_RETENTION_DAYS = 14;
/** Performance Insights' free tier. */
export const PERFORMANCE_INSIGHTS_RETENTION_DAYS = 7;
export const DATABASE_NAME = 'connector';
export const MASTER_USERNAME = 'connector';

export function databaseIdentifier(stackName: string): string {
  return `connector-${stackName}`;
}

/**
 * The URL the service and the migration read (CONNECTOR_DATABASE_URL). TLS
 * is required: the parameter group refuses plain connections.
 */
export function databaseUrl(args: {
  password: pulumi.Input<string>;
  address: pulumi.Input<string>;
  port: pulumi.Input<number>;
}): pulumi.Output<string> {
  return pulumi.secret(
    pulumi.interpolate`postgres://${MASTER_USERNAME}:${args.password}@${args.address}:${args.port}/${DATABASE_NAME}?sslmode=require`
  );
}

export function createDatabase(args: {
  tags: Record<string, string>;
  vpcId: pulumi.Input<string>;
  subnetIds: pulumi.Input<string>[];
  /** The service's and the migration's groups: the only clients. */
  clientSecurityGroupIds: pulumi.Input<string>[];
  kmsKeyArn: pulumi.Input<string>;
}): {
  instance: aws.rds.Instance;
  url: pulumi.Output<string>;
  ready: pulumi.Resource[];
} {
  const { tags } = args;
  const identifier = databaseIdentifier(stack);

  const securityGroup = new aws.ec2.SecurityGroup('connector-db-sg', {
    name: `${identifier}-db`,
    description: `connector-service database (${stack}): the tasks and the migration only`,
    vpcId: args.vpcId,
    // The database starts no connections.
    egress: [],
    tags,
  });
  const ingressRules = args.clientSecurityGroupIds.map(
    (clientId, index) =>
      new aws.vpc.SecurityGroupIngressRule(`connector-db-ingress-${index}`, {
        securityGroupId: securityGroup.id,
        description: 'Postgres from a connector client',
        ipProtocol: 'tcp',
        fromPort: POSTGRES_PORT,
        toPort: POSTGRES_PORT,
        referencedSecurityGroupId: clientId,
        tags,
      })
  );

  const subnetGroup = new aws.rds.SubnetGroup('connector-db-subnets', {
    name: `${identifier}-db`,
    description: `connector-service database (${stack}), private subnets`,
    subnetIds: args.subnetIds,
    tags,
  });

  const parameterGroup = new aws.rds.ParameterGroup('connector-db-params', {
    name: `${identifier}-db`,
    family: PARAMETER_GROUP_FAMILY,
    description: `connector-service database (${stack})`,
    parameters: [{ name: 'rds.force_ssl', value: '1' }],
    tags,
  });

  // Generated once and kept in Pulumi state (encrypted) and Doppler only;
  // alphanumeric, so the URL needs no escaping. Not RDS-managed: that rotates
  // in Secrets Manager, and the binary reads one URL from APP_SECRETS_JSON.
  const password = new random.RandomPassword('connector-db-password', {
    length: 40,
    special: false,
  });

  const instance = new aws.rds.Instance(
    'connector-db',
    {
      identifier,
      engine: 'postgres',
      engineVersion: ENGINE_VERSION,
      autoMinorVersionUpgrade: true,
      instanceClass: INSTANCE_CLASS,
      storageType: 'gp3',
      allocatedStorage: ALLOCATED_STORAGE_GB,
      maxAllocatedStorage: MAX_ALLOCATED_STORAGE_GB,
      storageEncrypted: true,
      kmsKeyId: args.kmsKeyArn,
      dbName: DATABASE_NAME,
      username: MASTER_USERNAME,
      password: password.result,
      port: POSTGRES_PORT,
      dbSubnetGroupName: subnetGroup.name,
      vpcSecurityGroupIds: [securityGroup.id],
      parameterGroupName: parameterGroup.name,
      publiclyAccessible: false,
      multiAz: true,
      deletionProtection: true,
      skipFinalSnapshot: false,
      finalSnapshotIdentifier: `${identifier}-final`,
      deleteAutomatedBackups: false,
      copyTagsToSnapshot: true,
      backupRetentionPeriod: BACKUP_RETENTION_DAYS,
      backupWindow: '03:00-04:00',
      maintenanceWindow: 'Mon:07:30-Mon:08:30',
      performanceInsightsEnabled: true,
      performanceInsightsKmsKeyId: args.kmsKeyArn,
      performanceInsightsRetentionPeriod: PERFORMANCE_INSIGHTS_RETENTION_DAYS,
      // The service signs in with the password; IAM auth stays off until it
      // can mint tokens.
      iamDatabaseAuthenticationEnabled: false,
      enabledCloudwatchLogsExports: ['postgresql', 'upgrade'],
      tags,
    },
    { protect: true }
  );

  return {
    instance,
    url: databaseUrl({
      password: password.result,
      address: instance.address,
      port: instance.port,
    }),
    // The migration needs its ingress rule as well as the instance.
    ready: [instance, ...ingressRules],
  };
}
