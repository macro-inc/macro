# Git over SSH to Forgejo (`settings.forgejo.ssh`): an internet-facing Network
# Load Balancer in the ALB's public subnets with a TCP listener on 22, an IP
# target group the Forgejo pod registers in on its SSH port (the cluster's
# TargetGroupBinding `forgejo-ssh`), the security group rules NLB -> pod, and
# an alias record for its own hostname. The ALB speaks only HTTP(S), so SSH
# can't share `forgejo.hostname`.
#
# The pod sees the load balancer's private addresses, not the client's
# (`preserve_client_ip` off): NetworkPolicy admits the SSH port from the ALB's
# subnets, which hold both load balancers and nothing else.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  inherit (settings) existing;
  cfg = settings.forgejo.ssh;
  clusterSg = ref "aws_eks_cluster.observability.vpc_config[0].cluster_security_group_id";
  publicSubnets = lib.listToAttrs (
    lib.imap0 (i: cidr: lib.nameValuePair "public_${toString i}" cidr) existing.albSubnetCidrs
  );
in
{
  # The ALB's subnets (Pulumi's, read only): public, in the zones the Forgejo
  # pod may run in.
  data.aws_subnet = lib.mapAttrs (_: cidr: {
    vpc_id = ref "data.aws_vpc.observability.id";
    cidr_block = cidr;
  }) publicSubnets;

  resource = {
    # A load balancer made without a security group can never get one.
    aws_security_group.forgejo_ssh = {
      name = cfg.name;
      description = "Forgejo SSH NLB";
      vpc_id = ref "data.aws_vpc.observability.id";
      tags.Name = cfg.name;
    };
    aws_vpc_security_group_ingress_rule =
      lib.listToAttrs (
        lib.imap0 (
          i: cidr:
          lib.nameValuePair "forgejo_ssh_${toString i}" {
            security_group_id = ref "aws_security_group.forgejo_ssh.id";
            cidr_ipv4 = cidr;
            ip_protocol = "tcp";
            from_port = 22;
            to_port = 22;
            description = "Git over SSH to Forgejo";
          }
        ) cfg.sourceCidrs
      )
      // {
        # Pods use the cluster security group (no security groups for pods).
        forgejo_ssh_from_nlb = {
          security_group_id = clusterSg;
          referenced_security_group_id = ref "aws_security_group.forgejo_ssh.id";
          ip_protocol = "tcp";
          from_port = cfg.port;
          to_port = cfg.port;
          description = "SSH to the EKS forgejo pods from the Forgejo SSH NLB";
        };
      };
    aws_vpc_security_group_egress_rule.forgejo_ssh_to_pods = {
      security_group_id = ref "aws_security_group.forgejo_ssh.id";
      referenced_security_group_id = clusterSg;
      ip_protocol = "tcp";
      from_port = cfg.port;
      to_port = cfg.port;
      description = "Forgejo SSH NLB to the EKS forgejo pods";
    };

    aws_lb.forgejo_ssh = {
      inherit (cfg) name;
      load_balancer_type = "network";
      internal = false;
      subnets = lib.mapAttrsToList (name: _: ref "data.aws_subnet.${name}.id") publicSubnets;
      security_groups = [ (ref "aws_security_group.forgejo_ssh.id") ];
      # The one pod is in one zone; each zone's node reaches it.
      enable_cross_zone_load_balancing = true;
      ip_address_type = "ipv4";
    };

    aws_lb_target_group.forgejo_ssh = {
      name = cfg.targetGroup;
      target_type = "ip";
      inherit (cfg) port;
      protocol = "TCP";
      vpc_id = ref "data.aws_vpc.observability.id";
      preserve_client_ip = "false";
      deregistration_delay = 30;
      health_check = {
        protocol = "TCP";
        port = "traffic-port";
        interval = 15;
        healthy_threshold = 2;
        unhealthy_threshold = 2;
      };
    };

    aws_lb_listener.forgejo_ssh = {
      load_balancer_arn = ref "aws_lb.forgejo_ssh.arn";
      port = 22;
      protocol = "TCP";
      default_action = [
        {
          type = "forward";
          target_group_arn = ref "aws_lb_target_group.forgejo_ssh.arn";
        }
      ];
    };

    # A for Forgejo's SSH node in the tailnet once its address is known
    # (`tailnetAddress`), until then for the NLB (IPv4 only). The tailnet
    # address is private: it routes only on a device in the tailnet or one
    # the node is shared into.
    aws_route53_record.forgejo_ssh = {
      zone_id = ref "data.aws_route53_zone.public.zone_id";
      name = cfg.hostname;
      type = "A";
    }
    // (
      if cfg.tailnetAddress != null then
        {
          ttl = 300;
          records = [ cfg.tailnetAddress ];
        }
      else
        {
          alias = {
            name = ref "aws_lb.forgejo_ssh.dns_name";
            zone_id = ref "aws_lb.forgejo_ssh.zone_id";
            evaluate_target_health = true;
          };
        }
    );

    # As modules/alarms.nix for the ALB's: no healthy Forgejo SSH target.
    aws_cloudwatch_metric_alarm = lib.optionalAttrs settings.forgejo.serving {
      forgejo_ssh_healthy = {
        alarm_name = "observability-k8s-forgejo-ssh-healthy";
        alarm_description = "No healthy forgejo pod behind ${cfg.hostname}:22.";
        namespace = "AWS/NetworkELB";
        metric_name = "HealthyHostCount";
        statistic = "Minimum";
        period = 60;
        evaluation_periods = 2;
        comparison_operator = "LessThanThreshold";
        threshold = 1;
        treat_missing_data = "breaching";
        alarm_actions = [ (ref "data.aws_sns_topic.alarms.arn") ];
        ok_actions = [ (ref "data.aws_sns_topic.alarms.arn") ];
        dimensions = {
          LoadBalancer = ref "aws_lb.forgejo_ssh.arn_suffix";
          TargetGroup = ref "aws_lb_target_group.forgejo_ssh.arn_suffix";
        };
      };
    };
  };

  output = {
    forgejo_ssh_target_group_name = {
      description = "Target group the forgejo-ssh Service binds to (TargetGroupBinding).";
      value = ref "aws_lb_target_group.forgejo_ssh.name";
    };
    forgejo_ssh_source_cidrs = {
      description = "Where the SSH NLB's traffic and health checks to the pod come from (allow in NetworkPolicy).";
      value = existing.albSubnetCidrs;
    };
  };
}
