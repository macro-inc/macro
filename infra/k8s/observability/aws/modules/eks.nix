# The EKS cluster, its managed node groups, add-ons and access entries.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  iam = import ./iam.nix;
  inherit (settings) cluster;

  attach = role: policy: {
    role = ref "aws_iam_role.${role}.name";
    policy_arn = iam.managed policy;
  };

  addonNames = {
    vpc_cni = "vpc-cni";
    kube_proxy = "kube-proxy";
    pod_identity_agent = "eks-pod-identity-agent";
    coredns = "coredns";
    ebs_csi = "aws-ebs-csi-driver";
  };

  addon =
    key: extra:
    {
      cluster_name = ref "aws_eks_cluster.observability.name";
      addon_name = addonNames.${key};
      # The default version for settings.cluster.version, so bumping the
      # cluster also upgrades the add-ons, after the control plane.
      addon_version = ref "data.aws_eks_addon_version.${key}.version";
      resolve_conflicts_on_create = "OVERWRITE";
      resolve_conflicts_on_update = "OVERWRITE";
    }
    // extra;

  nodeGroups = map (name: "aws_eks_node_group.${name}") (lib.attrNames cluster.nodeGroups);

  # Groups the cluster-autoscaler sizes, and groups with their own disk size
  # (their own launch template; the others share `node`).
  autoscaledGroups = lib.filterAttrs (_: group: group ? autoscaled) cluster.nodeGroups;
  ownDiskGroups = lib.filterAttrs (_: group: group ? diskGiB) cluster.nodeGroups;
  launchTemplate = name: if ownDiskGroups ? ${name} then name else "node";
  nodeRole = group: if group.role or null == "ci" then "ci_node" else "node";

  # IMDSv2 with hop limit 1: pods can't reach the node's instance role.
  mkLaunchTemplate = name: diskGiB: {
    inherit name;
    update_default_version = true;
    metadata_options = {
      http_endpoint = "enabled";
      http_tokens = "required";
      http_put_response_hop_limit = 1;
    };
    block_device_mappings = [
      {
        device_name = "/dev/xvda";
        ebs = {
          volume_type = "gp3";
          volume_size = diskGiB;
          encrypted = true;
          delete_on_termination = true;
        };
      }
    ];
    tag_specifications = [
      {
        resource_type = "instance";
        tags = settings.tags // {
          Name = name;
        };
      }
      {
        resource_type = "volume";
        tags = settings.tags;
      }
    ];
  };

  # The cluster-autoscaler's view of an autoscaled group's Auto Scaling
  # group: the discovery tag it finds the group by, and, to scale from zero
  # (no node to copy from), the labels and taints a new node will have.
  autoscalerTags =
    group:
    {
      "macro.com/cluster-autoscaler" = group.autoscaled;
    }
    # Without a node to look at, the autoscaler would otherwise take the
    # disk size from the launch template, which it may not read.
    // lib.optionalAttrs (group ? diskGiB) {
      "k8s.io/cluster-autoscaler/node-template/resources/ephemeral-storage" =
        "${toString group.diskGiB}Gi";
    }
    // lib.mapAttrs' (
      key: value: lib.nameValuePair "k8s.io/cluster-autoscaler/node-template/label/${key}" value
    ) (group.labels or { })
    // lib.listToAttrs (
      map (
        taint:
        lib.nameValuePair "k8s.io/cluster-autoscaler/node-template/taint/${taint.key}" "${taint.value}:${
          {
            NO_SCHEDULE = "NoSchedule";
            NO_EXECUTE = "NoExecute";
            PREFER_NO_SCHEDULE = "PreferNoSchedule";
          }
          .${taint.effect}
        }"
      ) (group.taints or [ ])
    );

  # Created before the nodes so they join with networking and Pod Identity.
  beforeNodes = [
    "aws_eks_addon.vpc_cni"
    "aws_eks_addon.kube_proxy"
    "aws_eks_addon.pod_identity_agent"
  ];
in
{
  data.aws_eks_addon_version = lib.mapAttrs (_: name: {
    addon_name = name;
    kubernetes_version = cluster.version;
    most_recent = false;
  }) addonNames;

  variable = {
    public_access_cidrs = {
      type = "list(string)";
      description = "CIDRs allowed to reach the cluster's public API endpoint.";
      default = cluster.publicAccessCidrs;
      validation = [
        {
          condition = ref "length(var.public_access_cidrs) > 0 && !contains(var.public_access_cidrs, \"0.0.0.0/0\")";
          error_message = "List the operators' addresses; 0.0.0.0/0 is not allowed.";
        }
      ];
    };
  };

  resource = {
    # Created before the cluster so EKS doesn't create it with no retention.
    aws_cloudwatch_log_group.cluster = {
      name = "/aws/eks/${cluster.name}/cluster";
      retention_in_days = cluster.logRetentionDays;
    };

    aws_iam_role = {
      cluster = {
        name = "observability-k8s-cluster";
        assume_role_policy = builtins.toJSON (
          iam.trust "eks.amazonaws.com" [
            "sts:AssumeRole"
            "sts:TagSession"
          ]
        );
      };
      node = {
        name = "observability-k8s-node";
        assume_role_policy = builtins.toJSON (iam.trust "ec2.amazonaws.com" [ "sts:AssumeRole" ]);
      };
      # Nodes that run untrusted CI jobs (node group role "ci"): the kubelet,
      # the VPC CNI and image pulls only (aws_iam_role_policy.ci_node), no
      # SSM.
      ci_node = {
        name = "observability-k8s-ci-node";
        assume_role_policy = builtins.toJSON (iam.trust "ec2.amazonaws.com" [ "sts:AssumeRole" ]);
      };
      # Cluster admin for IAM users tagged `settings.cluster.adminTag`. Only
      # users: a role session's tags can come from whoever assumed it, a
      # user's only from IAM admins. Its one IAM permission is reading this
      # cluster (aws_iam_role_policy.admin); its power is the access entry.
      admin = {
        name = cluster.adminRole;
        max_session_duration = 3600;
        assume_role_policy = builtins.toJSON (
          let
            assumedBy = value: condition: {
              Effect = "Allow";
              Principal.AWS = "arn:aws:iam::${settings.accountId}:root";
              Action = "sts:AssumeRole";
              Condition = {
                StringEquals = {
                  "aws:PrincipalTag/${cluster.adminTag}" = value;
                  "aws:PrincipalType" = "User";
                };
              }
              // condition;
            };
          in
          iam.policy [
            (assumedBy "admin" { Bool."aws:MultiFactorAuthPresent" = "true"; })
            (assumedBy "automation" { })
          ]
        );
      };
    };

    # `update-kubeconfig` from a profile that assumes the admin role.
    aws_iam_role_policy.admin = {
      name = "describe-cluster";
      role = ref "aws_iam_role.admin.id";
      policy = builtins.toJSON (
        iam.policy [
          {
            Effect = "Allow";
            Action = "eks:DescribeCluster";
            Resource = ref "aws_eks_cluster.observability.arn";
          }
        ]
      );
    };

    # Nodes get what the kubelet, the VPC CNI, image pulls and SSM need, and no
    # S3 or Secrets Manager access: workloads use Pod Identity.
    aws_iam_role_policy_attachment = {
      cluster = attach "cluster" "AmazonEKSClusterPolicy";
      node_worker = attach "node" "AmazonEKSWorkerNodePolicy";
      node_cni = attach "node" "AmazonEKS_CNI_Policy";
      node_ecr = attach "node" "AmazonEC2ContainerRegistryPullOnly";
      node_ssm = attach "node" "AmazonSSMManagedInstanceCore";
      ci_node_worker = attach "ci_node" "AmazonEKSWorkerNodePolicy";
    };

    # The `ci` nodes' CNI and image-pull permissions, narrower than the
    # managed policies the other nodes use: a CI job can become root on its
    # node through the runners' privileged Docker (../cluster README "Forgejo
    # runners") and with it use this role. Network interfaces only in this
    # VPC (instances, which have no VPC condition key, only this cluster's),
    # and image pulls only from the EKS add-on registry, where the node's
    # DaemonSet images come from; runner and job images are public.
    aws_iam_role_policy.ci_node = {
      name = "cni-and-image-pulls";
      role = ref "aws_iam_role.ci_node.id";
      policy = builtins.toJSON (
        iam.policy [
          {
            Effect = "Allow";
            Action = [
              "ec2:DescribeInstances"
              "ec2:DescribeInstanceTypes"
              "ec2:DescribeNetworkInterfaces"
              "ec2:DescribeSubnets"
              "ec2:DescribeTags"
              "ecr:GetAuthorizationToken"
            ];
            Resource = "*";
          }
          {
            Effect = "Allow";
            Action = [
              "ec2:CreateNetworkInterface"
              "ec2:AttachNetworkInterface"
              "ec2:DetachNetworkInterface"
              "ec2:DeleteNetworkInterface"
              "ec2:ModifyNetworkInterfaceAttribute"
              "ec2:AssignPrivateIpAddresses"
              "ec2:UnassignPrivateIpAddresses"
            ];
            Resource = map (type: "arn:aws:ec2:${settings.region}:${settings.accountId}:${type}/*") [
              "network-interface"
              "subnet"
              "security-group"
            ];
            Condition.StringEquals."ec2:Vpc" = ref "data.aws_vpc.observability.arn";
          }
          # A network interface being created has no VPC key yet; its subnet
          # and security groups (above) do.
          {
            Effect = "Allow";
            Action = "ec2:CreateNetworkInterface";
            Resource = "arn:aws:ec2:${settings.region}:${settings.accountId}:network-interface/*";
          }
          {
            Effect = "Allow";
            Action = [
              "ec2:AttachNetworkInterface"
              "ec2:DetachNetworkInterface"
              "ec2:ModifyNetworkInterfaceAttribute"
            ];
            Resource = "arn:aws:ec2:${settings.region}:${settings.accountId}:instance/*";
            Condition.StringEquals."aws:ResourceTag/eks:cluster-name" = cluster.name;
          }
          {
            Effect = "Allow";
            Action = "ec2:CreateTags";
            Resource = "arn:aws:ec2:${settings.region}:${settings.accountId}:network-interface/*";
            Condition.StringEquals."ec2:Vpc" = ref "data.aws_vpc.observability.arn";
          }
          {
            Effect = "Allow";
            Action = [
              "ecr:BatchGetImage"
              "ecr:GetDownloadUrlForLayer"
              "ecr:BatchCheckLayerAvailability"
            ];
            Resource = "arn:aws:ecr:${settings.region}:${settings.eksAddonRegistryAccount}:repository/*";
          }
        ]
      );
    };

    aws_eks_cluster.observability = {
      inherit (cluster) name version;
      role_arn = ref "aws_iam_role.cluster.arn";
      vpc_config = {
        subnet_ids = ref "local.private_subnet_ids";
        endpoint_private_access = true;
        endpoint_public_access = true;
        public_access_cidrs = ref "var.public_access_cidrs";
      };
      access_config = {
        authentication_mode = "API";
        # Only the access entries below grant access, not whoever applied.
        bootstrap_cluster_creator_admin_permissions = false;
      };
      # The add-ons below are EKS-managed from the start.
      bootstrap_self_managed_addons = false;
      # At the end of standard support EKS upgrades the cluster instead of
      # moving it to extended support, which costs six times as much.
      upgrade_policy.support_type = "STANDARD";
      enabled_cluster_log_types = [
        "api"
        "audit"
        "authenticator"
      ];
      depends_on = [
        "aws_cloudwatch_log_group.cluster"
        "aws_iam_role_policy_attachment.cluster"
      ];
    };

    aws_eks_access_entry.admin = {
      cluster_name = ref "aws_eks_cluster.observability.name";
      principal_arn = ref "aws_iam_role.admin.arn";
      type = "STANDARD";
    };
    aws_eks_access_policy_association.admin = {
      cluster_name = ref "aws_eks_cluster.observability.name";
      principal_arn = ref "aws_eks_access_entry.admin.principal_arn";
      policy_arn = "arn:aws:eks::aws:cluster-access-policy/AmazonEKSClusterAdminPolicy";
      access_scope.type = "cluster";
    };

    aws_eks_addon = {
      vpc_cni = addon "vpc_cni" {
        configuration_values = builtins.toJSON { enableNetworkPolicy = "true"; };
      };
      kube_proxy = addon "kube_proxy" { };
      pod_identity_agent = addon "pod_identity_agent" { };
      coredns = addon "coredns" { depends_on = nodeGroups; };
      ebs_csi = addon "ebs_csi" {
        pod_identity_association = {
          service_account = settings.serviceAccounts.ebsCsi.name;
          role_arn = ref "aws_iam_role.pod_ebsCsi.arn";
        };
        depends_on = nodeGroups ++ [
          "aws_iam_role_policy_attachment.pod_ebsCsi"
        ];
      };
    };

    aws_launch_template = {
      node = mkLaunchTemplate "observability-k8s-node" cluster.nodes.diskGiB;
    }
    // lib.mapAttrs (
      name: group: mkLaunchTemplate "observability-k8s-${name}" group.diskGiB
    ) ownDiskGroups;

    # One node per AZ in each group: a group spans the three private subnets
    # and its Auto Scaling group balances across them. Updates surge a new node
    # before draining an old one, one at a time.
    aws_eks_node_group = lib.mapAttrs (
      name: group:
      {
        cluster_name = ref "aws_eks_cluster.observability.name";
        node_group_name = name;
        node_role_arn = ref "aws_iam_role.${nodeRole group}.arn";
        # Nodes follow the control plane in the same apply, one at a time.
        version = ref "aws_eks_cluster.observability.version";
        subnet_ids = ref "local.private_subnet_ids";
        ami_type = group.amiType or cluster.nodes.amiType;
        capacity_type = "ON_DEMAND";
        instance_types = [ group.instanceType ];
        scaling_config =
          if group ? autoscaled then
            {
              desired_size = group.min;
              min_size = group.min;
              max_size = group.max;
            }
          else
            {
              desired_size = group.count;
              min_size = group.count;
              max_size = group.count * 2;
            };
        update_config.max_unavailable = 1;
        launch_template = {
          id = ref "aws_launch_template.${launchTemplate name}.id";
          version = ref "aws_launch_template.${launchTemplate name}.latest_version";
        };
        depends_on =
          beforeNodes
          ++ [
            # Until these exist the new subnets use the main route table: no NAT.
            "aws_route_table_association.private_b"
            "aws_route_table_association.private_c"
          ]
          ++ (
            if nodeRole group == "ci_node" then
              [
                "aws_iam_role_policy_attachment.ci_node_worker"
                "aws_iam_role_policy.ci_node"
              ]
            else
              [
                "aws_iam_role_policy_attachment.node_worker"
                "aws_iam_role_policy_attachment.node_cni"
                "aws_iam_role_policy_attachment.node_ecr"
                "aws_iam_role_policy_attachment.node_ssm"
              ]
          );
      }
      // lib.optionalAttrs (group ? labels) { inherit (group) labels; }
      // lib.optionalAttrs (group ? taints) { taint = group.taints; }
      # The cluster-autoscaler owns the size of an autoscaled group.
      // lib.optionalAttrs (group ? autoscaled) {
        lifecycle.ignore_changes = [ "scaling_config[0].desired_size" ];
      }
    ) cluster.nodeGroups;

    # EKS doesn't copy a node group's tags to its Auto Scaling group; these
    # go on the group itself (not its instances) for the cluster-autoscaler.
    aws_autoscaling_group_tag = lib.concatMapAttrs (
      name: group:
      lib.mapAttrs' (
        key: value:
        lib.nameValuePair
          "${name}_${
            lib.replaceStrings [ "/" "." "-" ] [ "_" "_" "_" ] (
              lib.removePrefix "k8s.io/cluster-autoscaler/" key
            )
          }"
          {
            autoscaling_group_name = ref "aws_eks_node_group.${name}.resources[0].autoscaling_groups[0].name";
            tag = {
              inherit key value;
              propagate_at_launch = false;
            };
          }
      ) (autoscalerTags group)
    ) autoscaledGroups;
  };
}
