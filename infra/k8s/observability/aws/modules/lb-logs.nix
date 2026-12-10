# Load balancer logs (`settings.lbLogs`): a private bucket (SSE-S3, which
# load balancer log delivery needs; TLS only; no public access; objects expire
# after `expireDays`) and VPC flow logs of the Forgejo SSH NLB's network
# interfaces, one per public subnet, into `forgejo-ssh/`. The bucket policy
# also admits ALB access logs under `alb/` (Elastic Load Balancing's log
# delivery) for when the Pulumi stack's ALB turns them on.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  inherit (settings) existing accountId region;
  cfg = settings.lbLogs;
  arn = ref "aws_s3_bucket.lb_logs.arn";
  sshName = settings.forgejo.ssh.name;
  # One NLB interface in each of the ALB's subnets (forgejo-ssh.nix).
  subnets = lib.listToAttrs (
    lib.imap0 (
      i: _: lib.nameValuePair "forgejo_ssh_${toString i}" "public_${toString i}"
    ) existing.albSubnetCidrs
  );
in
{
  data.aws_network_interface = lib.mapAttrs (_: subnet: {
    filter = [
      {
        name = "description";
        values = [ "ELB \${aws_lb.forgejo_ssh.arn_suffix}" ];
      }
      {
        name = "subnet-id";
        values = [ (ref "data.aws_subnet.${subnet}.id") ];
      }
    ];
  }) subnets;

  resource = {
    aws_s3_bucket.lb_logs = {
      inherit (cfg) bucket;
      force_destroy = false;
      lifecycle.prevent_destroy = true;
    };
    aws_s3_bucket_ownership_controls.lb_logs = {
      bucket = ref "aws_s3_bucket.lb_logs.id";
      rule.object_ownership = "BucketOwnerEnforced";
    };
    aws_s3_bucket_public_access_block.lb_logs = {
      bucket = ref "aws_s3_bucket.lb_logs.id";
      block_public_acls = true;
      block_public_policy = true;
      ignore_public_acls = true;
      restrict_public_buckets = true;
    };
    aws_s3_bucket_server_side_encryption_configuration.lb_logs = {
      bucket = ref "aws_s3_bucket.lb_logs.id";
      rule = [ { apply_server_side_encryption_by_default.sse_algorithm = "AES256"; } ];
    };
    aws_s3_bucket_lifecycle_configuration.lb_logs = {
      bucket = ref "aws_s3_bucket.lb_logs.id";
      rule = [
        {
          id = "expire";
          status = "Enabled";
          filter.prefix = "";
          expiration.days = cfg.expireDays;
          abort_incomplete_multipart_upload.days_after_initiation = 1;
        }
      ];
    };
    aws_s3_bucket_policy.lb_logs = {
      bucket = ref "aws_s3_bucket.lb_logs.id";
      policy = builtins.toJSON {
        Version = "2012-10-17";
        Statement = [
          {
            Sid = "DenyInsecureTransport";
            Effect = "Deny";
            Principal = "*";
            Action = "s3:*";
            Resource = [
              arn
              "${arn}/*"
            ];
            Condition.Bool."aws:SecureTransport" = "false";
          }
          # ALB access logs. us-east-2 predates the service principal: its
          # load balancers deliver as the regional Elastic Load Balancing
          # account; the service principal is for newer regions.
          {
            Sid = "AlbAccessLogsRegionalAccount";
            Effect = "Allow";
            Principal.AWS = "arn:aws:iam::${settings.lbLogs.elbAccount}:root";
            Action = "s3:PutObject";
            Resource = "${arn}/alb/AWSLogs/${accountId}/*";
          }
          {
            Sid = "AlbAccessLogs";
            Effect = "Allow";
            Principal.Service = "logdelivery.elasticloadbalancing.amazonaws.com";
            Action = "s3:PutObject";
            Resource = "${arn}/alb/AWSLogs/${accountId}/*";
          }
          # VPC flow logs and NLB access logs.
          {
            Sid = "LogDeliveryWrite";
            Effect = "Allow";
            Principal.Service = "delivery.logs.amazonaws.com";
            Action = "s3:PutObject";
            Resource = "${arn}/*";
            Condition = {
              StringEquals = {
                "aws:SourceAccount" = accountId;
                "s3:x-amz-acl" = "bucket-owner-full-control";
              };
              ArnLike."aws:SourceArn" = "arn:aws:logs:${region}:${accountId}:*";
            };
          }
          {
            Sid = "LogDeliveryAclCheck";
            Effect = "Allow";
            Principal.Service = "delivery.logs.amazonaws.com";
            Action = "s3:GetBucketAcl";
            Resource = arn;
            Condition = {
              StringEquals."aws:SourceAccount" = accountId;
              ArnLike."aws:SourceArn" = "arn:aws:logs:${region}:${accountId}:*";
            };
          }
        ];
      };
      depends_on = [ "aws_s3_bucket_public_access_block.lb_logs" ];
    };

    # Who connects to Git over SSH: the NLB's interfaces see the client's
    # address on the way in.
    aws_flow_log = lib.mapAttrs (name: _: {
      eni_id = ref "data.aws_network_interface.${name}.id";
      traffic_type = "ALL";
      log_destination_type = "s3";
      log_destination = "${arn}/forgejo-ssh/";
      max_aggregation_interval = 60;
      destination_options = {
        file_format = "plain-text";
        per_hour_partition = true;
      };
      tags.Name = "${sshName}-${name}";
      depends_on = [ "aws_s3_bucket_policy.lb_logs" ];
    }) subnets;
  };
}
