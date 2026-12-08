# One IAM role per service account, bound with EKS Pod Identity. The same
# least-privilege split as the host's systemd units: each backend (and
# Forgejo) reaches only its own bucket. Loki and Tempo may also use the host's bucket of their kind,
# which they take over at the switch.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  iam = import ./iam.nix;
  sa = settings.serviceAccounts;

  newBucket = name: ref "aws_s3_bucket.${name}.arn";
  hostBucket = kind: ref "local.host_bucket_arns.${kind}";
  bucketAccess = arns: [
    {
      Effect = "Allow";
      Action = [
        "s3:ListBucket"
        "s3:GetBucketLocation"
        "s3:ListBucketMultipartUploads"
      ];
      Resource = arns;
    }
    {
      Effect = "Allow";
      Action = [
        "s3:GetObject"
        "s3:PutObject"
        "s3:DeleteObject"
        "s3:AbortMultipartUpload"
        "s3:ListMultipartUploadParts"
      ];
      Resource = map (arn: "${arn}/*") arns;
    }
  ];

  # Inline policy per role; `null` for a role that only takes a managed policy.
  policies = {
    loki = bucketAccess [
      (newBucket "loki")
      (hostBucket "logs")
    ];
    tempo = bucketAccess [
      (newBucket "tempo")
      (hostBucket "traces")
    ];
    mimir = bucketAccess [ (newBucket "mimir") ];

    # As the host's Grafana: CloudWatch reads for the prod alert rules and
    # dashboards (prod is us-east-1), and the team email contact point. Plus
    # CloudWatch Logs Insights, read-only, on `settings.grafanaLogGroups` in
    # production's region (logs that reach only CloudWatch Logs): list log
    # groups and stop queries anywhere there; start queries, read their
    # results and read fields only on those groups.
    grafana =
      let
        logs = settings.grafanaLogGroups;
        logGroupArn = name: "arn:aws:logs:${logs.region}:${settings.accountId}:log-group:${name}";
      in
      [
        {
          Effect = "Allow";
          Action = [
            "cloudwatch:ListMetrics"
            "cloudwatch:GetMetricData"
            "cloudwatch:GetMetricStatistics"
          ];
          Resource = "*";
          Condition.StringEquals."aws:RequestedRegion" = [
            "us-east-1"
            "us-east-2"
          ];
        }
        {
          Effect = "Allow";
          Action = [
            "logs:DescribeLogGroups"
            "logs:StopQuery"
          ];
          Resource = "*";
          Condition.StringEquals."aws:RequestedRegion" = logs.region;
        }
        {
          Effect = "Allow";
          Action = [
            "logs:StartQuery"
            "logs:GetLogGroupFields"
            "logs:GetQueryResults"
          ];
          Resource = lib.concatMap (name: [
            (logGroupArn name)
            "${logGroupArn name}:*"
          ]) logs.names;
        }
        {
          Effect = "Allow";
          Action = [ "sns:Publish" ];
          Resource = ref "data.aws_sns_topic.alarms.arn";
        }
      ];

    # The cluster's cloudwatch-metrics Alloy: finds prod's load balancer
    # target groups by their tags and reads their metrics, in prod's region.
    cloudwatchMetrics = [
      {
        Effect = "Allow";
        Action = [
          "cloudwatch:ListMetrics"
          "cloudwatch:GetMetricData"
          "tag:GetResources"
        ];
        Resource = "*";
        Condition.StringEquals."aws:RequestedRegion" = "us-east-1";
      }
    ];

    externalSecrets = [
      {
        Effect = "Allow";
        Action = [
          "secretsmanager:GetSecretValue"
          "secretsmanager:DescribeSecret"
        ];
        Resource = [
          (ref "data.aws_secretsmanager_secret.observability.arn")
          (ref "aws_db_instance.grafana.master_user_secret[0].secret_arn")
          "arn:aws:secretsmanager:${settings.region}:${settings.accountId}:secret:${settings.clusterSecretPrefix}*"
          # Forgejo's: its hand-set secrets and its RDS-managed database secret.
          "arn:aws:secretsmanager:${settings.region}:${settings.accountId}:secret:${settings.forgejo.secretPrefix}*"
          (ref "aws_db_instance.forgejo.master_user_secret[0].secret_arn")
        ];
      }
    ];

    # Only TargetGroupBinding: register and deregister pod IPs in this
    # layer's target groups (the ALB's, the private ingest NLB's and Forgejo's SSH NLB's). The controller creates no load balancers, and
    # the security group rules for ALB -> pods are in modules/edge.nix.
    loadBalancerController = [
      {
        Effect = "Allow";
        Action = [
          "elasticloadbalancing:Describe*"
          "ec2:DescribeAvailabilityZones"
          "ec2:DescribeInstances"
          "ec2:DescribeNetworkInterfaces"
          "ec2:DescribeSecurityGroups"
          "ec2:DescribeSubnets"
          "ec2:DescribeVpcs"
        ];
        Resource = "*";
      }
      {
        Effect = "Allow";
        Action = [
          "elasticloadbalancing:RegisterTargets"
          "elasticloadbalancing:DeregisterTargets"
        ];
        Resource = lib.mapAttrsToList (name: _: ref "aws_lb_target_group.${name}.arn") settings.hosts ++ [
          (ref "aws_lb_target_group.private_ingest.arn")
          (ref "aws_lb_target_group.forgejo_ssh.arn")
        ];
      }
    ];

    ebsCsi = null;

    # Forgejo's object storage: its own bucket, nothing else.
    forgejo = bucketAccess [ (newBucket "forgejo") ];

    # The cluster-autoscaler: reads every Auto Scaling group (it discovers by
    # tag) and the instance types and node group it builds a node template
    # from when a group is at zero, but changes only groups tagged for it
    # (`settings.cluster.nodeGroups.*.autoscaled`, modules/eks.nix), never the
    # fixed node groups.
    clusterAutoscaler =
      let
        autoscaled = lib.filterAttrs (_: group: group ? autoscaled) settings.cluster.nodeGroups;
      in
      [
        {
          Effect = "Allow";
          Action = [
            "autoscaling:DescribeAutoScalingGroups"
            "autoscaling:DescribeAutoScalingInstances"
            "autoscaling:DescribeLaunchConfigurations"
            "autoscaling:DescribeScalingActivities"
            "autoscaling:DescribeTags"
            "ec2:DescribeImages"
            "ec2:DescribeInstanceTypes"
            "ec2:DescribeLaunchTemplateVersions"
            "ec2:GetInstanceTypesFromInstanceRequirements"
          ];
          Resource = "*";
        }
        {
          Effect = "Allow";
          Action = "eks:DescribeNodegroup";
          Resource = lib.mapAttrsToList (name: _: ref "aws_eks_node_group.${name}.arn") autoscaled;
        }
        {
          Effect = "Allow";
          Action = [
            "autoscaling:SetDesiredCapacity"
            "autoscaling:TerminateInstanceInAutoScalingGroup"
          ];
          Resource = "*";
          Condition.StringEquals."aws:ResourceTag/macro.com/cluster-autoscaler" = lib.unique (
            lib.mapAttrsToList (_: group: group.autoscaled) autoscaled
          );
        }
      ];
  };

  roleName = key: "observability-k8s-${sa.${key}.name}";

  role = key: {
    name = roleName key;
    assume_role_policy = builtins.toJSON {
      Version = "2012-10-17";
      Statement = [
        {
          Effect = "Allow";
          Principal.Service = "pods.eks.amazonaws.com";
          Action = [
            "sts:AssumeRole"
            "sts:TagSession"
          ];
          # Pod Identity's session tags: only this cluster's one service
          # account can take the role, even if another association named it.
          Condition.StringEquals = {
            "aws:RequestTag/eks-cluster-arn" =
              "arn:aws:eks:${settings.region}:${settings.accountId}:cluster/${settings.cluster.name}";
            "aws:RequestTag/kubernetes-namespace" = sa.${key}.namespace;
            "aws:RequestTag/kubernetes-service-account" = sa.${key}.name;
          };
        }
      ];
    };
  };

  forRoles = f: lib.mapAttrs' (key: value: lib.nameValuePair "pod_${key}" (f key value));
in
{
  resource = {
    aws_iam_role = forRoles (key: _: role key) sa;

    aws_iam_role_policy = forRoles (key: statements: {
      name = roleName key;
      role = ref "aws_iam_role.pod_${key}.id";
      policy = builtins.toJSON (iam.policy statements);
    }) (lib.filterAttrs (_: statements: statements != null) policies);

    aws_iam_role_policy_attachment.pod_ebsCsi = {
      role = ref "aws_iam_role.pod_ebsCsi.name";
      policy_arn = iam.managed "service-role/AmazonEBSCSIDriverPolicy";
    };

    # The EBS CSI driver's association is made by its add-on (modules/eks.nix).
    aws_eks_pod_identity_association = forRoles (key: account: {
      cluster_name = ref "aws_eks_cluster.observability.name";
      inherit (account) namespace;
      service_account = account.name;
      role_arn = ref "aws_iam_role.pod_${key}.arn";
    }) (removeAttrs sa [ "ebsCsi" ]);
  };
}
