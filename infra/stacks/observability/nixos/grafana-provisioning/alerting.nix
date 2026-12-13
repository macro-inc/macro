# Grafana alerting provisioning: contact points, the notification policy, the
# rule groups (`rules`, and the SLO ones in `sloRules`) and the mute timings,
# as the provisioning documents Grafana reads.
#
# `goalertUrl` is where Grafana reaches GoAlert's API, without a trailing slash.
# The contact points read `$GRAFANA_ALERT_TOPIC_ARN`, `$GOALERT_GRAFANA_KEY`
# and `$GOALERT_GRAFANA_NOTIFY_KEY` from Grafana's environment.
{ lib, goalertUrl }:
let
  # Datadog's monitors, ported in shadow (datadog/default.nix).
  datadog = import ./datadog { inherit lib; };
  # Service level objectives' burn-rate rules (slo/default.nix).
  slo = import ./slo { inherit lib; };
  # Error tracking's dashboard and its series-bounds rule (error-tracking.nix).
  errorTracking = import ./error-tracking.nix { inherit lib; };
  # The connector service's rules (connector.nix).
  connector = import ./connector.nix { inherit lib; };
  # A mute timing that covers all time: a route with it sends nothing.
  muteAlways = "always";
  # Reduce query A to one value per series (B), then compare it (C).
  expressions = reducer: condition: [
    {
      refId = "B";
      datasourceUid = "__expr__";
      relativeTimeRange = {
        from = 0;
        to = 0;
      };
      model = {
        refId = "B";
        type = "reduce";
        expression = "A";
        inherit reducer;
      };
    }
    {
      refId = "C";
      datasourceUid = "__expr__";
      relativeTimeRange = {
        from = 0;
        to = 0;
      };
      model = {
        refId = "C";
        type = "math";
        expression = condition;
      };
    }
  ];

  # Prod rules: a critical and a warning rule per entry in prod-alerts.nix,
  # or one critical rule for an entry with a recovery threshold, each linked
  # to that entry's panel on the "Prod alerts" dashboard.
  prodAlerts = import ./prod-alerts.nix;
  prodRule =
    alert:
    {
      severity,
      # The expressions after query A, ending in the condition C.
      steps,
    }:
    let
      environment = alert.environment or "prod";
    in
    {
      uid = "${alert.uid}-${if severity == "critical" then "crit" else "warn"}";
      title = "[${lib.toUpper environment}] ${alert.title} (${severity})";
      condition = "C";
      for = "0s";
      # Sparse CloudWatch counters have no datapoints when idle.
      noDataState = "OK";
      execErrState = "Error";
      isPaused = false;
      labels = {
        inherit environment severity;
        inherit (alert) service;
        # Only critical alerts page, through GoAlert.
        pages = lib.boolToString ((alert.pages or false) && severity == "critical");
      }
      // alert.labels or { };
      # Grafana turns the dashboard and panel annotations into the panel link
      # in the rule view. GoAlert's details list annotations but not Grafana's
      # panel link, so `panel_url` repeats it. `externalURL` is the runtime
      # root_url; trim its trailing slash.
      annotations = {
        summary = alert.title;
        inherit (alert) description;
        runbook_url = "https://github.com/macro-inc/macro/blob/main/docs/runbooks/${alert.runbook}";
        panel_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/${prodAlerts.dashboardUid}?viewPanel=${toString alert.panelId}'';
        __dashboardUid__ = prodAlerts.dashboardUid;
        __panelId__ = toString alert.panelId;
      };
      data = [
        {
          refId = "A";
          datasourceUid = "cloudwatch";
          relativeTimeRange = {
            from = alert.window;
            to = 0;
          };
          model = prodAlerts.cloudwatchQuery alert.metric;
        }
      ]
      ++ steps;
    };
  # A rule whose condition C compares query A reduced to B.
  prodBandRule =
    alert:
    { severity, condition }:
    prodRule alert {
      inherit severity;
      steps = expressions alert.reducer condition;
    };
  # One critical rule that fires once B (query A reduced with `reducer`) is
  # past `critical` and resolves once R (reduced with `recoverReducer`) is
  # back past `recover`. D is 2 to fire, 1 to keep the current state and 0 to
  # resolve; C's recovery threshold holds the state while D is 1. A value
  # that isn't a number counts as back, as in prodRulePairWith.
  prodRecoveringRule =
    alert:
    let
      above = alert.firesWhen == "above";
      reduce = refId: reducer: {
        inherit refId;
        datasourceUid = "__expr__";
        relativeTimeRange = {
          from = 0;
          to = 0;
        };
        model = {
          inherit refId reducer;
          type = "reduce";
          expression = "A";
        };
      };
      past =
        value: inclusive: threshold:
        "(is_number(${value}) && ${value} ${if above then ">" else "<"}${lib.optionalString inclusive "="} ${builtins.toJSON threshold})";
      # CloudWatch leaves out minutes it has no point for, so a reduced
      # window can be one sample. Firing waits for a point a minute, less
      # the newest, which often arrives late.
      fires = "(${past "$B" true alert.critical} && $N >= ${toString (alert.window / 60 - 1)})";
    in
    assert lib.assertMsg (
      !(alert ? warning)
    ) "${alert.uid}: a recovery threshold takes a critical threshold only";
    assert lib.assertMsg (
      if above then alert.recover < alert.critical else alert.recover > alert.critical
    ) "${alert.uid}: `recover` lies short of `critical`";
    prodRule alert {
      severity = "critical";
      steps = [
        (reduce "B" alert.reducer)
        (reduce "R" alert.recoverReducer)
        (lib.recursiveUpdate (reduce "N" "count") { model.settings.mode = "dropNN"; })
        {
          refId = "D";
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = "D";
            type = "math";
            # Back is strictly under `recover` for an alert that fires above,
            # and at or over it for one that fires below.
            expression = "${fires} + ${past "$R" above alert.recover}";
          };
        }
        {
          refId = "C";
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = "C";
            type = "threshold";
            expression = "D";
            conditions = [
              {
                evaluator = {
                  type = "gt";
                  params = [ 1.5 ];
                };
                unloadEvaluator = {
                  type = "lt";
                  params = [ 0.5 ];
                };
              }
            ];
          };
        }
      ];
    };
  # Warning and critical are mutually exclusive bands, as in the dev rules.
  #
  # A window with no datapoints reduces to NaN, not to no data, and a
  # comparison with NaN is NaN, which Grafana treats as firing; noDataState
  # never sees it. So each condition holds only for a number, and an entry
  # with `noData = "Alerting"` fires its critical rule on NaN too. An entry's
  # optional `floor`, a math expression over its inputs, must also hold.
  prodRulePairWith =
    makeRule: alert:
    let
      critical = builtins.toJSON alert.critical;
      warning = builtins.toJSON (alert.warning or null);
      past = if alert.firesWhen == "above" then ">" else "<";
      within = if alert.firesWhen == "above" then "<=" else ">=";
      floor = lib.optionalString (alert ? floor) " && ${alert.floor}";
      criticalBand = "$B ${past} ${critical}${floor}";
    in
    [
      (makeRule alert {
        severity = "critical";
        condition =
          if (alert.noData or "OK") == "Alerting" then
            "!is_number($B) || ${criticalBand}"
          else
            "is_number($B) && ${criticalBand}";
      })
    ]
    # An entry without `warning` has only its critical rule.
    ++ lib.optional (alert ? warning) (
      makeRule alert {
        severity = "warning";
        condition = "is_number($B) && $B ${past} ${warning} && $B ${within} ${critical}${floor}";
      }
    );
  prodRules = lib.concatMap (
    row:
    lib.concatMap (
      alert:
      if alert ? recover then [ (prodRecoveringRule alert) ] else prodRulePairWith prodBandRule alert
    ) row.alerts
  ) prodAlerts.rows;

  # Email Focus rollout rules: the go/stop numbers in email-focus.nix, linked
  # to their panels on the "Email Focus rollout" dashboard. They notify and
  # never page.
  emailFocus = import ./email-focus.nix;
  focusRule =
    check:
    { severity, condition }:
    {
      uid = "${check.uid}-${if severity == "critical" then "crit" else "warn"}";
      title = "[PROD] ${check.title} (${severity})";
      condition = "C";
      for = "0s";
      # Every counter is published each minute, so no data means the worker
      # isn't publishing, or no samples for a percentile: nothing to judge.
      # Checks with `noData = "Alerting"` fire on it, as critical: the
      # heartbeat, for a worker that stopped, and consumer lag, for a group
      # MSK stopped reporting.
      noDataState = if severity == "critical" then check.noData or "OK" else "OK";
      execErrState = "Error";
      isPaused = false;
      labels = {
        environment = "prod";
        inherit severity;
        service = "email-focus-worker";
        pages = "false";
      };
      annotations = {
        summary = check.title;
        inherit (check) description;
        runbook_url = "https://github.com/macro-inc/macro/blob/main/docs/runbooks/${emailFocus.runbook}";
        panel_url = ''{{ reReplaceAll "/$" "" externalURL }}/d/${emailFocus.dashboardUid}?viewPanel=${toString check.panelId}'';
        __dashboardUid__ = emailFocus.dashboardUid;
        __panelId__ = toString check.panelId;
      };
      # Each input queried alone and reduced to its one value (see
      # email-focus.nix), then the check's value (B) and its threshold (C).
      data =
        map (input: {
          refId = "${input.id}_query";
          datasourceUid = "cloudwatch";
          relativeTimeRange = {
            from = check.window - 60;
            to = 0;
          };
          model = emailFocus.query "prod" check.window input // {
            refId = "${input.id}_query";
          };
        }) check.inputs
        ++ map (input: {
          refId = input.id;
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = input.id;
            type = "reduce";
            expression = "${input.id}_query";
            reducer = "last";
          };
        }) check.inputs
        ++ [
          {
            refId = "B";
            datasourceUid = "__expr__";
            relativeTimeRange = {
              from = 0;
              to = 0;
            };
            model = {
              refId = "B";
              type = "math";
              expression = check.value;
            };
          }
          (lib.last (expressions "last" condition))
        ];
    };
  focusRules = lib.concatMap (prodRulePairWith focusRule) emailFocus.checks;
in
{
  contactPoints = {
    apiVersion = 1;
    # Grafana keeps removed provisioned contact points until told to delete
    # them. GoAlert now posts to the channel instead.
    deleteContactPoints = [
      {
        orgId = 1;
        uid = "macro-alerts";
      }
    ];
    contactPoints = [
      {
        orgId = 1;
        name = "Macro team email";
        receivers = [
          {
            uid = "macro-team-sns";
            type = "sns";
            disableResolveMessage = false;
            settings = {
              sigv4.region = "us-east-2";
              topic_arn = "$GRAFANA_ALERT_TOPIC_ARN";
            };
          }
        ];
      }
      {
        orgId = 1;
        name = "GoAlert";
        receivers = [
          {
            uid = "goalert";
            type = "webhook";
            disableResolveMessage = false;
            # GoAlert closes the alert when Grafana sends the resolved notification.
            settings = {
              url = "${goalertUrl}/api/v2/grafana/incoming?token=$GOALERT_GRAFANA_KEY";
              httpMethod = "POST";
            };
          }
        ];
      }
      {
        orgId = 1;
        name = "GoAlert notify";
        receivers = [
          {
            uid = "goalert-notify";
            type = "webhook";
            disableResolveMessage = false;
            # GoAlert's `Notify` service, whose policy posts to the channel.
            settings = {
              url = "${goalertUrl}/api/v2/grafana/incoming?token=$GOALERT_GRAFANA_NOTIFY_KEY";
              httpMethod = "POST";
            };
          }
        ];
      }
    ];
  };
  # Every prod alert goes to GoAlert, which posts it to the Macro Alerts
  # channel and re-posts until acknowledged. Paging criticals go to the
  # paging service, everything else to `Notify`. GoAlert dedups by alert
  # fingerprint, so repeats only refresh the open alert.
  #
  # One alert per notification (`...`): GoAlert's Grafana handler keeps only
  # the first 10 alerts of a notification, so a group's resolves past the
  # tenth were dropped and their GoAlert alerts stayed open for good.
  policies = {
    apiVersion = 1;
    policies = [
      {
        orgId = 1;
        receiver = "GoAlert notify";
        group_by = [ "..." ];
        group_wait = "30s";
        group_interval = "5m";
        repeat_interval = "4h";
        routes = [
          # Shadow rules (datadog/) notify and never page, whatever their
          # severity; one whose Datadog monitor sends nothing (dev and
          # staging) sends nothing either.
          {
            receiver = "GoAlert notify";
            object_matchers = [
              [
                "shadow"
                "="
                "datadog"
              ]
            ];
            repeat_interval = "1h";
            routes = [
              {
                receiver = "GoAlert notify";
                object_matchers = [
                  [
                    "datadog_route"
                    "="
                    "silent"
                  ]
                ];
                mute_time_intervals = [ muteAlways ];
              }
              # A shadow whose Datadog monitor is shown to post the same
              # alerts to Macro Alerts sends nothing while Datadog's stands.
              # A separate shadow feed needs its own GoAlert service and
              # channel first.
              {
                receiver = "GoAlert notify";
                object_matchers = [
                  [
                    "duplicate_delivery"
                    "="
                    "datadog"
                  ]
                ];
                mute_time_intervals = [ muteAlways ];
              }
            ];
          }
          # SLO burn-rate rules (slo/) are in shadow too: one alert per
          # service, objective and tier, however many of its windows burn.
          # Only the fast tier notifies; the slow tier (the budget gone in
          # 10 to 28 days) shows on the On call dashboard's SLO burn list.
          # A slow-burn alert open in GoAlert when this mute landed gets no
          # resolve and is closed by hand.
          {
            receiver = "GoAlert notify";
            object_matchers = [
              [
                "shadow"
                "="
                "slo"
              ]
            ];
            repeat_interval = "4h";
            routes = [
              {
                receiver = "GoAlert notify";
                object_matchers = [
                  [
                    "burn"
                    "="
                    "slow"
                  ]
                ];
                mute_time_intervals = [ muteAlways ];
              }
            ];
          }
          # Dev rules labelled `goalert=notify` (prod-alerts.nix) notify
          # GoAlert like prod ones; other dev rules email the team.
          {
            receiver = "GoAlert notify";
            object_matchers = [
              [
                "environment"
                "="
                "dev"
              ]
              [
                "goalert"
                "="
                "notify"
              ]
            ];
          }
          {
            receiver = "Macro team email";
            object_matchers = [
              [
                "environment"
                "="
                "dev"
              ]
            ];
            # One email per rule, not per alert.
            group_by = [
              "grafana_folder"
              "alertname"
              "severity"
              "pages"
            ];
          }
          {
            receiver = "GoAlert";
            object_matchers = [
              [
                "pages"
                "="
                "true"
              ]
              [
                "severity"
                "="
                "critical"
              ]
            ];
            repeat_interval = "1h";
          }
          {
            receiver = "GoAlert notify";
            object_matchers = [
              [
                "severity"
                "="
                "critical"
              ]
            ];
            repeat_interval = "1h";
          }
        ];
      }
    ];
  };
  rules = {
    apiVersion = 1;
    groups = [
      {
        orgId = 1;
        name = "Prod";
        folder = "Macro";
        interval = "1m";
        rules = prodRules;
      }
      {
        orgId = 1;
        name = "Email Focus";
        folder = "Macro";
        interval = "1m";
        rules = focusRules;
      }
    ]
    ++ datadog.groups
    ++ [
      errorTracking.group
      connector.group
    ];
    # Grafana keeps a provisioned rule removed from its file until told to
    # delete it; deleting a rule that is already gone does nothing.
    # The Datadog dev migration rules are Datadog shadows now: dd-1291772 is
    # `document-text-extractor-dev` and dd-1013923 `dss-errors-dev`, and
    # dd-4876245 read a log notification-service no longer writes
    # (datadog/logs.nix). The rest are shadows of retired Datadog monitors
    # (the rollout-era GraphQL soup capacity ones and the email backfill
    # depth anomaly), dropped warning bands (link maintenance age, DSS 5xx and
    # SES sends), and
    # `rds-storage-utilization` for the four MacroDB instances, whose storage
    # autoscales past the size the rule divided by (datadog/rds.nix). The
    # error tracking new and spiking issue rules are the dashboard's now
    # (error-tracking.nix).
    deleteRules =
      map
        (uid: {
          orgId = 1;
          inherit uid;
        })
        (
          [
            "dd-1291772-critical"
            "dd-1291772-warning"
            "dd-1013923-critical"
            "dd-1013923-warning"
            "dd-4876245-critical"
            "dd-4876245-warning"
            # graphql-soup-db-connections
            "dd-add1694e3413-crit"
            "dd-add1694e3413-warn"
            # graphql-soup-dss-cpu
            "dd-f00cd0de5171-crit"
            "dd-f00cd0de5171-warn"
            # graphql-soup-dss-tasks
            "dd-7b40471539a0-crit"
            "dd-7b40471539a0-warn"
            # graphql-soup-alb-bytes
            "dd-8bcd81d22e0f-crit"
            "dd-8bcd81d22e0f-warn"
            # graphql-soup-alb-connections
            "dd-9faf0b2728eb-crit"
            "dd-9faf0b2728eb-warn"
            # sqs-email-backfill-backlog-anomaly
            "dd-72a2745db8c3-crit"
            # sqs-link-maintenance-age's warning
            "dd-966546e0837b-warn"
            # graphql-soup-dss-5xx's and ses-high-email-sends' warnings
            "dd-62f0debe358f-warn"
            "dd-2ac9f2f73291-warn"
            # graphql-soup-db-cpu, a copy of macrodb-cpu, and
            # graphql-soup-resolver-error-logs' warning
            "dd-b927fd7a67ca-crit"
            "dd-b927fd7a67ca-warn"
            "dd-82fa3bf33c03-warn"
            # macrodb-free-storage-forecast, a free-bytes forecast that
            # autoscaling reset (datadog/macrodb.nix)
            "dd-b9093b523f81-crit"
            "errors-new-prod"
            "errors-new-dev"
            "errors-spike-prod"
            "errors-spike-dev"
            # The connector's prod no-telemetry rule, a warning since a
            # telemetry gap paged as an outage (connector.nix).
            "connector-no-data-crit"
          ]
          ++
            lib.concatMap
              (
                instance:
                let
                  # datadog/default.nix's uid for a monitor's part.
                  key = builtins.substring 0 12 (builtins.hashString "sha256" "rds-storage-utilization/${instance}");
                in
                [
                  "dd-${key}-crit"
                  "dd-${key}-warn"
                ]
              )
              [
                "macro-db-prod"
                "macro-db-prod-read-replica"
                "macro-db-dev"
                "macro-db-dev-read-replica"
              ]
        );
  };
  # The SLO rules, as a document of their own: they are nearly half a
  # megabyte, so the cluster keeps them out of the ConfigMap that holds the
  # rest.
  sloRules = {
    apiVersion = 1;
    inherit (slo) groups;
  }
  // lib.optionalAttrs (slo.deleteRules != [ ]) { inherit (slo) deleteRules; };
  inherit muteAlways;
  muteTimings = {
    apiVersion = 1;
    muteTimes = [
      {
        orgId = 1;
        name = muteAlways;
        time_intervals = [
          {
            times = [
              {
                start_time = "00:00";
                end_time = "24:00";
              }
            ];
          }
        ];
      }
    ];
  };
}
