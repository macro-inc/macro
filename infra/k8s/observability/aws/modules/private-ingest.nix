# The private path into OTLP ingest for senders in other AWS accounts: an
# internal Network Load Balancer in its own two subnets (the edge zones), a
# TLS listener with the stack's certificate for `otlp.macro-internal.com`, an
# IP target group the cluster's edge nginx pods register in
# (TargetGroupBinding, as for the ALB), and a PrivateLink endpoint service
# that only `settings.privateIngest.allowedPrincipals` may connect to; their
# connections are accepted automatically (README "Private ingest").
#
# A sender's interface endpoint delivers through the load balancer, so the
# pods see the load balancer's addresses: NetworkPolicy admits the edge port
# from its subnets (`private_ingest_source_cidrs`), which hold nothing else.
{ lib, settings, ... }:
let
  inherit (lib.tf) ref;
  inherit (settings) edge;
  cfg = settings.privateIngest;
  clusterSg = ref "aws_eks_cluster.observability.vpc_config[0].cluster_security_group_id";
  zones = lib.mapAttrsToList (zone: _: "${settings.region}${zone}") cfg.subnets;
in
assert lib.assertMsg
  (lib.sort lib.lessThan zones == lib.sort lib.lessThan settings.existing.albZones)
  "privateIngest.subnets must be in the edge zones (existing.albZones): the edge pods run only there";
{
  resource = {
    aws_subnet = lib.mapAttrs' (
      zone: cidr:
      lib.nameValuePair "private_ingest_${zone}" {
        vpc_id = ref "data.aws_vpc.observability.id";
        availability_zone = "${settings.region}${zone}";
        cidr_block = cidr;
        map_public_ip_on_launch = false;
        tags.Name = "observability-k8s-private-ingest-${zone}";
      }
    ) cfg.subnets;

    # The private route table, as the cluster's subnets: the load balancer
    # only answers, so it needs no route out.
    aws_route_table_association = lib.mapAttrs' (
      zone: _:
      lib.nameValuePair "private_ingest_${zone}" {
        subnet_id = ref "aws_subnet.private_ingest_${zone}.id";
        route_table_id = ref "data.aws_route_table.private.id";
      }
    ) cfg.subnets;

    # A load balancer made without a security group can never get one, so it
    # has one from the start. Endpoint traffic isn't held to its inbound
    # rules (the endpoint service decides who connects); inside the VPC only
    # TLS on 443 reaches it, and it reaches only the edge pods.
    aws_security_group.private_ingest = {
      name = "observability-k8s-private-ingest";
      description = "Private OTLP ingest NLB";
      vpc_id = ref "data.aws_vpc.observability.id";
      tags.Name = "observability-k8s-private-ingest";
    };
    aws_vpc_security_group_ingress_rule = {
      private_ingest_tls = {
        security_group_id = ref "aws_security_group.private_ingest.id";
        cidr_ipv4 = ref "data.aws_vpc.observability.cidr_block";
        ip_protocol = "tcp";
        from_port = 443;
        to_port = 443;
        description = "TLS to the private ingest NLB from inside the VPC";
      };
      # Pods use the cluster security group (no security groups for pods).
      edge_from_private_ingest = {
        security_group_id = clusterSg;
        referenced_security_group_id = ref "aws_security_group.private_ingest.id";
        ip_protocol = "tcp";
        from_port = edge.port;
        to_port = edge.port;
        description = "Edge nginx pods from the private ingest NLB";
      };
    };
    aws_vpc_security_group_egress_rule.private_ingest_to_edge = {
      security_group_id = ref "aws_security_group.private_ingest.id";
      referenced_security_group_id = clusterSg;
      ip_protocol = "tcp";
      from_port = edge.port;
      to_port = edge.port;
      description = "Private ingest NLB to the EKS edge nginx pods";
    };

    aws_lb.private_ingest = {
      inherit (cfg) name;
      load_balancer_type = "network";
      internal = true;
      subnets = lib.mapAttrsToList (zone: _: ref "aws_subnet.private_ingest_${zone}.id") cfg.subnets;
      security_groups = [ (ref "aws_security_group.private_ingest.id") ];
      enforce_security_group_inbound_rules_on_private_link_traffic = "off";
      # Each zone's node sends to the edge pods in both zones.
      enable_cross_zone_load_balancing = true;
      ip_address_type = "ipv4";
    };

    aws_lb_target_group.private_ingest = {
      name = cfg.targetGroup;
      target_type = "ip";
      port = edge.port;
      protocol = "TCP";
      vpc_id = ref "data.aws_vpc.observability.id";
      # The pods see the load balancer's address, never the sender's: an
      # endpoint's traffic has no client address to keep.
      preserve_client_ip = "false";
      deregistration_delay = 30;
      health_check = {
        protocol = "HTTP";
        path = edge.healthPath;
        port = "traffic-port";
        matcher = "200";
        interval = 15;
        healthy_threshold = 2;
        unhealthy_threshold = 2;
      };
    };

    # TLS ends here, with the stack's certificate (it names the OTLP
    # hostname): the sender's endpoint and private zone keep that name, so the
    # certificate matches. The pods get plain HTTP, as from the ALB.
    aws_lb_listener.private_ingest = {
      load_balancer_arn = ref "aws_lb.private_ingest.arn";
      port = 443;
      protocol = "TLS";
      certificate_arn = ref "data.aws_lb_listener.https.certificate_arn";
      ssl_policy = cfg.sslPolicy;
      default_action = [
        {
          type = "forward";
          target_group_arn = ref "aws_lb_target_group.private_ingest.arn";
        }
      ];
    };

    # No acceptance step: the allowed principals are the only ones who can
    # ask, so each of their connections is accepted on request.
    aws_vpc_endpoint_service.private_ingest = {
      acceptance_required = false;
      network_load_balancer_arns = [ (ref "aws_lb.private_ingest.arn") ];
      allowed_principals = cfg.allowedPrincipals;
      # AWS lists the service's own region among the supported ones; naming
      # it too keeps the plan from trying to remove it.
      supported_regions = cfg.supportedRegions ++ [ settings.region ];
      supported_ip_address_types = [ "ipv4" ];
      tags.Name = "observability-k8s-private-ingest";
    };

    # As modules/alarms.nix for the ALB's target groups: no healthy edge pod
    # behind the private path.
    aws_cloudwatch_metric_alarm.private_ingest_healthy = {
      alarm_name = "observability-k8s-otlp-private-healthy";
      alarm_description = "No healthy edge nginx pod behind the private OTLP ingest NLB.";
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
        LoadBalancer = ref "aws_lb.private_ingest.arn_suffix";
        TargetGroup = ref "aws_lb_target_group.private_ingest.arn_suffix";
      };
    };
  };

  output = {
    private_ingest_service_name = {
      description = "The PrivateLink endpoint service a sender's interface endpoint names (README \"Private ingest\").";
      value = ref "aws_vpc_endpoint_service.private_ingest.service_name";
    };
    private_ingest_service_id = {
      description = "The endpoint service's ID, for listing its connections.";
      value = ref "aws_vpc_endpoint_service.private_ingest.id";
    };
    private_ingest_target_group_arn = {
      description = "The private ingest NLB's target group (the edge's TargetGroupBinding `otlp-private`).";
      value = ref "aws_lb_target_group.private_ingest.arn";
    };
    private_ingest_source_cidrs = {
      description = "Where the private ingest NLB's traffic and health checks to the pods come from (allow in NetworkPolicy).";
      value = lib.attrValues cfg.subnets;
    };
  };
}
