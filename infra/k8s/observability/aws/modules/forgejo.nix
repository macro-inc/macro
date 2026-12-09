# Forgejo's AWS resources besides its bucket (modules/buckets.nix), role
# (modules/pod-identity.nix), ALB route (`hosts.forgejo`, modules/edge.nix) and
# CI node group (modules/eks.nix): its database, its Secrets Manager secrets
# (created empty, set by hand) and the daily backup of its repository volume.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  iam = import ./iam.nix;
  forgejo = settings.forgejo;
  db = forgejo.db;
  secretKey = name: "forgejo_${lib.replaceStrings [ "-" ] [ "_" ] name}";
in
{
  resource = {
    # As Grafana's database (modules/rds.nix), but single-AZ: Forgejo is one
    # replica and the git data is on its volume, not here.
    aws_db_subnet_group.forgejo = {
      name = db.identifier;
      subnet_ids = ref "local.private_subnet_ids";
    };

    aws_security_group.forgejo_db = {
      name = "${db.identifier}-db";
      description = "Forgejo Postgres; only the EKS cluster pods and nodes";
      vpc_id = ref "data.aws_vpc.observability.id";
    };
    aws_vpc_security_group_ingress_rule.forgejo_db_from_cluster = {
      security_group_id = ref "aws_security_group.forgejo_db.id";
      referenced_security_group_id = ref "aws_eks_cluster.observability.vpc_config[0].cluster_security_group_id";
      ip_protocol = "tcp";
      from_port = 5432;
      to_port = 5432;
      description = "Postgres from the EKS cluster security group";
    };

    # Postgres 17's default already refuses unencrypted connections; this
    # keeps it so whatever the default becomes.
    aws_db_parameter_group.forgejo = {
      name = db.identifier;
      family = "postgres${db.engineVersion}";
      description = "Forgejo Postgres: TLS only";
      parameter = [
        {
          name = "rds.force_ssl";
          value = "1";
          # What RDS reports back for it; anything else is a diff on every plan.
          apply_method = "pending-reboot";
        }
      ];
    };

    aws_db_instance.forgejo = {
      inherit (db) identifier;
      engine = "postgres";
      engine_version = db.engineVersion;
      instance_class = db.instanceClass;
      allocated_storage = db.storageGiB;
      storage_type = "gp3";
      storage_encrypted = true;
      multi_az = false;
      db_name = db.name;
      username = db.username;
      manage_master_user_password = true;
      parameter_group_name = ref "aws_db_parameter_group.forgejo.name";
      db_subnet_group_name = ref "aws_db_subnet_group.forgejo.name";
      vpc_security_group_ids = [ (ref "aws_security_group.forgejo_db.id") ];
      publicly_accessible = false;
      auto_minor_version_upgrade = true;
      backup_retention_period = db.backupDays;
      backup_window = "03:00-03:30";
      maintenance_window = "sun:04:00-sun:04:30";
      copy_tags_to_snapshot = true;
      deletion_protection = true;
      skip_final_snapshot = false;
      final_snapshot_identifier = "${db.identifier}-final";
      # Changes wait for the maintenance window unless applied by hand.
      apply_immediately = false;
      lifecycle.prevent_destroy = true;
    };

    aws_secretsmanager_secret_rotation.forgejo_db = {
      secret_id = ref "aws_db_instance.forgejo.master_user_secret[0].secret_arn";
      rotate_immediately = false;
      rotation_rules = {
        schedule_expression = db.passwordRotation.schedule;
        duration = db.passwordRotation.window;
      };
    };

    # Metadata only: no version, so no value in this config or its state.
    # README "Forgejo" says what goes in each and how to set it.
    aws_secretsmanager_secret = lib.listToAttrs (
      map (
        name:
        lib.nameValuePair (secretKey name) {
          name = "${forgejo.secretPrefix}${name}";
          description = "Forgejo ${name}, set by hand (infra/k8s/observability/aws README)";
        }
      ) forgejo.secrets
    );

    # Daily backups of the repository volume. Its StorageClass is shared, so
    # the volume is chosen by the namespace tag the EBS CSI driver puts on it.
    aws_backup_vault.forgejo.name = forgejo.backup.vault;

    aws_backup_plan.forgejo = {
      name = forgejo.backup.vault;
      rule = [
        {
          rule_name = "daily";
          target_vault_name = ref "aws_backup_vault.forgejo.name";
          schedule = forgejo.backup.schedule;
          lifecycle.delete_after = forgejo.backup.keepDays;
        }
      ];
    };

    aws_iam_role.forgejo_backup = {
      name = "observability-k8s-forgejo-backup";
      assume_role_policy = builtins.toJSON (iam.trust "backup.amazonaws.com" [ "sts:AssumeRole" ]);
    };
    aws_iam_role_policy_attachment = {
      forgejo_backup = {
        role = ref "aws_iam_role.forgejo_backup.name";
        policy_arn = iam.managed "service-role/AWSBackupServiceRolePolicyForBackup";
      };
      forgejo_restore = {
        role = ref "aws_iam_role.forgejo_backup.name";
        policy_arn = iam.managed "service-role/AWSBackupServiceRolePolicyForRestores";
      };
    };

    # EBS volumes (`resources`) and the tag (`condition`) must both match.
    aws_backup_selection.forgejo = {
      name = "forgejo-repositories";
      plan_id = ref "aws_backup_plan.forgejo.id";
      iam_role_arn = ref "aws_iam_role.forgejo_backup.arn";
      resources = [ "arn:aws:ec2:${settings.region}:${settings.accountId}:volume/*" ];
      condition = [
        {
          string_equals = [
            {
              key = "aws:ResourceTag/${forgejo.backup.volumeTag.key}";
              inherit (forgejo.backup.volumeTag) value;
            }
          ];
        }
      ];
    };
  };
}
