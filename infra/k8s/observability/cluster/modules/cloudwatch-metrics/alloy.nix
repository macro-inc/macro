# The cloudwatch-metrics Alloy's configuration: the prod load balancer counts
# the SLO and on-call dashboards read (`albMetrics` in the host stack's
# grafana-provisioning/slo/default.nix), from CloudWatch to Mimir.
#
# CloudWatch's GetMetricData returns each target group's 5-minute bucket that
# ended five minutes ago (`delay`; later data still changes it before then),
# stamped with the bucket's start (`add_cloudwatch_timestamp`). Scraped every
# half bucket, each bucket is read twice: a slow scrape never skips one, and
# the second copy, same time and value, is dropped. A bucket with no data
# (no 5xx) has no sample.
#
# The exporter finds target groups by tags (`environment` and each service's
# `alb.project`), which also brings in a few other target groups of the same
# projects; the relabel keeps only the objectives' own. A latency bound is
# its own statistic (`TC(:<seconds>)`), requested only for the services
# that use it. About 70 metrics a scrape, $12 a month.
{ lib, mimirPush }:
let
  slo = import ../../../../../stacks/observability/nixos/grafana-provisioning/slo { inherit lib; };
  inherit (slo) albMetrics objectives;
  inherit (albMetrics) series;
  services = objectives.services;
  bucket = "${toString (albMetrics.bucket / 60)}m";
  scrapeInterval = "${toString (albMetrics.bucket / 2)}s";

  quote = builtins.toJSON;
  list = items: "[${lib.concatMapStringsSep ", " quote items}]";
  # Indents every non-empty line of `text` by `n` spaces.
  indent =
    n: text:
    lib.concatMapStringsSep "\n" (
      line: if line == "" then "" else lib.fixedWidthString n " " "" + line
    ) (lib.splitString "\n" text);
  block = header: body: "${header} {\n${indent 2 (lib.concatStringsSep "\n" body)}\n}";
  attr = key: value: "${key} = ${if builtins.isList value then list value else quote value}";

  projects = ss: "^(${lib.concatMapStringsSep "|" (s: s.alb.project) (lib.unique ss)})$";
  metric =
    metricName: statistics:
    block "metric" [
      (attr "name" metricName)
      (attr "statistics" statistics)
    ];
  discovery =
    ss: metrics:
    block "discovery" (
      [
        (attr "type" "AWS/ApplicationELB")
        (attr "regions" [ "us-east-1" ])
        "search_tags = { environment = \"^prod$\", project = ${quote (projects ss)} }"
        (attr "dimension_name_requirements" [
          "LoadBalancer"
          "TargetGroup"
        ])
        (attr "period" bucket)
        (attr "length" bucket)
        (attr "delay" bucket)
        "add_cloudwatch_timestamp = true"
        "nil_to_zero = false"
      ]
      ++ metrics
    );

  counts = discovery services (
    map (s: metric s.metricName [ s.statistic ]) [
      series.requests
      series.errors
      series.responses
    ]
  );
  withinJobs = map (
    seconds:
    discovery (builtins.filter (s: s.latency.seconds == seconds) services) [
      (metric series.within.metricName [ (albMetrics.withinStatistic seconds) ])
    ]
  ) albMetrics.bounds;

  # YACE's name for a statistic: aws_applicationelb_<metric>_<statistic>,
  # snake case, punctuation as `_`.
  yaceName = {
    requests = "aws_applicationelb_request_count_sum";
    errors = "aws_applicationelb_httpcode_target_5_xx_count_sum";
    responses = "aws_applicationelb_target_response_time_sample_count";
  };
  # TC(:1.024) -> aws_applicationelb_target_response_time_tc__1_024_
  withinYace = "aws_applicationelb_target_response_time_tc__([0-9]+)_([0-9]+)_";

  rule = attrs: block "rule" (lib.mapAttrsToList attr attrs);
  rename =
    key:
    rule {
      source_labels = [ "__name__" ];
      regex = yaceName.${key};
      target_label = "__name__";
      replacement = series.${key}.name;
    };

  relabel = [
    (rule {
      source_labels = [ "__name__" ];
      regex = "${lib.concatStringsSep "|" (lib.attrValues yaceName)}|${withinYace}";
      action = "keep";
    })
    (rule {
      source_labels = [ "dimension_TargetGroup" ];
      regex = lib.concatMapStringsSep "|" (s: s.alb.targetGroup) services;
      action = "keep";
    })
  ]
  ++ map (
    s:
    rule {
      source_labels = [ "dimension_TargetGroup" ];
      regex = s.alb.targetGroup;
      target_label = "service";
      replacement = s.service;
    }
  ) services
  ++ [
    (rule {
      source_labels = [ "dimension_TargetGroup" ];
      target_label = "target_group";
    })
    (rule {
      source_labels = [ "dimension_LoadBalancer" ];
      target_label = "load_balancer";
    })
    (rule {
      source_labels = [ "__name__" ];
      regex = withinYace;
      target_label = "le";
      replacement = "$1.$2";
    })
    (rule {
      source_labels = [ "__name__" ];
      regex = withinYace;
      target_label = "__name__";
      replacement = series.within.name;
    })
  ]
  ++ map rename [
    "requests"
    "errors"
    "responses"
  ]
  ++ [
    (rule {
      target_label = "job";
      replacement = albMetrics.job;
    })
    (rule {
      regex = "__name__|job|service|target_group|load_balancer|le";
      action = "labelkeep";
    })
  ];
in
lib.concatStringsSep "\n\n" [
  (block ''prometheus.exporter.cloudwatch "alb"'' (
    [
      (attr "sts_region" "us-east-1")
      "aws_sdk_version_v2 = true"
      counts
    ]
    ++ withinJobs
  ))
  (block ''prometheus.scrape "alb"'' [
    "targets = prometheus.exporter.cloudwatch.alb.targets"
    (attr "job_name" albMetrics.job)
    (attr "scrape_interval" scrapeInterval)
    (attr "scrape_timeout" "60s")
    "forward_to = [prometheus.relabel.alb.receiver]"
  ])
  ''
    // Only the objectives' target groups, under the names and labels the
    // dashboards read.
    ${block ''prometheus.relabel "alb"'' (
      [ "forward_to = [prometheus.remote_write.mimir.receiver]" ] ++ relabel
    )}''
  (block ''prometheus.remote_write "mimir"'' [
    (block "endpoint" [ (attr "url" mimirPush) ])
  ])
]
+ "\n"
