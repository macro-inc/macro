# Error tracking: what Datadog's Error Tracking does for the backend, from the
# same tap as the derived metrics. Every error span and error-or-worse log
# record of a backend service becomes one sample of `macro.error_tracking.events`,
# labelled with its issue: the service, where it happened (`operation`), its
# type and its message with the values taken out. `issue` is a short hash of
# those, the same in every environment.
#
# - Spans: any span whose status is an error. `operation` is its route
#   (`http.route`), else its queue (`messaging.destination.name`), else its
#   name; `error_type` its exception's type, else `error.type`, else its HTTP
#   status; the message is its status message, else its exception's.
# - Logs: `operation` is the module that logged it (`target`, `code.namespace`);
#   `error_type` its `exception.type`, `error.type` or `error.kind`; the
#   message is its body, then `: ` and the first line of its error
#   (`error`, `error.message`, `exception.message`).
#
# Not the browser (`web-app`), local stacks or CI: their errors aren't the
# backend's, and local runs loop.
#
# A message keeps its first line and loses what varies: credentials (bearer,
# `token=`, JWTs), URLs, UUIDs, emails, hex ids, numbers, quoted single words.
# At most 160 characters. It is a label, so free text the rules miss (a name
# in an error) is stored as Loki and Tempo already store it; alerts leave it
# out. The recording rules remember at most 5000 issues (see `rules`), and
# Mimir caps the raw metric at 50k series (`max_global_series_per_metric`), so
# a message the normalisation misses stops there; an alert fires when the raw
# metric has had 10k series in an hour, or the remembered issues near full.
#
# spans.nix and logs.nix take `selections`, `metrics` and the statements below
# into their definitions; alloy.nix runs them:
#
# - `tap`: in alloy-ingest, before the tap strips attributes: copy what the
#   tap would drop (status message, log body) into attributes it keeps.
# - `tapEvents` (spans): the same for exception events, before they go.
# - `carry`: the attributes the statements read, which the tap keeps.
# - `prepare`: in derived-metrics, before the tags are set: build the issue.
#
# `rules` are the Mimir recording rules the dashboard and alerts read
# (infra/stacks/observability/nixos/grafana-provisioning/error-tracking.nix).
{ lib }:
let
  ottl = import ./ottl.nix;
  inherit (ottl) attr;
  all = lib.concatStringsSep " and ";
  isString = key: "IsString(${attr key})";
  nonEmpty = key: "${isString key} and ${attr key} != \"\"";

  # Our attributes; nothing a sender writes starts with this.
  key = name: "macro.error.${name}";
  a = name: attr (key name);

  backend =
    let
      env = name: ''resource.attributes["${name}"]'';
      notIn =
        values:
        "not (${
          lib.concatMapStringsSep " or " (
            v: "${env "deployment.environment"} == \"${v}\" or ${env "deployment.environment.name"} == \"${v}\""
          ) values
        })";
    in
    [
      ''resource.attributes["service.name"] != "web-app"''
      ''resource.attributes["telemetry.sdk.language"] != "webjs"''
      (notIn [
        "local"
        "ci"
      ])
    ];

  # Datadog's status of a record (logs.nix), error and worse.
  errorOrWorse =
    let
      pattern = "(err|fatal|crit|panic|emerg|alert)";
    in
    ''((IsString(attributes["level"]) and IsMatch(attributes["level"], "(?i)^${pattern}")) or (not IsString(attributes["level"]) and ((severity_number >= 17 and severity_number <= 24) or (severity_number == SEVERITY_NUMBER_UNSPECIFIED and IsMatch(severity_text, "(?i)^${pattern}")))))'';

  spanSelection = [ "status.code == STATUS_CODE_ERROR" ] ++ backend;
  logSelection = [ errorOrWorse ] ++ backend;

  # The last statement that applies wins: sources run from the last resort to
  # the first choice.
  firstOf =
    selected: target: sources:
    map (source: "set(${a target}, ${source.value}) where ${selected} and ${source.when}") (
      lib.reverseList sources
    );
  fromAttr = name: {
    value = attr name;
    when = nonEmpty name;
  };

  message = a "message";
  search = a "search";
  # Each pattern with what replaces it, in order.
  normalise =
    selected:
    let
      on =
        target: pattern: replacement:
        ''replace_pattern(${target}, "${pattern}", "${replacement}") where ${selected} and ${target} != nil'';
    in
    map (pair: on message (builtins.elemAt pair 0) (builtins.elemAt pair 1)) [
      # The first line only: Rust's error chains continue on the next.
      [
        "(?s)[\\\\r\\\\n].*$"
        ""
      ]
      # Credentials an error may quote: everything after an authorization or
      # cookie header or field (a cookie holds several), a bearer or basic
      # credential, the value of a secret-looking key (`access_token=`,
      # `"password": "…"`, `session_id:`), a JWT.
      [
        "(?i)\\\\b(authorization|cookie)([\\\"']?\\\\s*[:=]\\\\s*).*$"
        "\${1}\${2}<redacted>"
      ]
      [
        "(?i)\\\\b(bearer|basic)\\\\s+[^\\\\s,;\\\"']+"
        "\${1} <redacted>"
      ]
      [
        "(?i)([a-z0-9_-]*(?:token|secret|passw(?:or)?d|api[_-]?key|access[_-]?key|private[_-]?key|session|sid|credential)[a-z0-9_-]*[\\\"']?\\\\s*[:=]\\\\s*)(\\\"(?:[^\\\"\\\\\\\\]|\\\\\\\\.)*\\\"?|'(?:[^'\\\\\\\\]|\\\\\\\\.)*'?|[^\\\\s,;\\\"'&}]+)"
        "\${1}<redacted>"
      ]
      [
        "eyJ[A-Za-z0-9_-]+[.][A-Za-z0-9_-]+([.][A-Za-z0-9_-]+)?"
        "<jwt>"
      ]
      [
        "[a-zA-Z][a-zA-Z0-9+.-]*://[^\\\\s\\\"'<>]+"
        "<url>"
      ]
      [
        "[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}"
        "<uuid>"
      ]
      [
        "[^\\\\s@\\\"'<>()\\\\[\\\\],;:]+@[^\\\\s@\\\"'<>()\\\\[\\\\],;:]+[.][A-Za-z]{2,}"
        "<email>"
      ]
      # Hex ids and hashes (ingest hashes emails to hex): a digit, eight or more.
      [
        "\\\\b[a-fA-F]*[0-9][0-9a-fA-F]{7,}\\\\b"
        "<hex>"
      ]
      [
        "[0-9]+([.][0-9]+)?"
        "<n>"
      ]
      # A quoted word is a value; quoted text with spaces is usually the
      # message's own.
      [
        "\\\"[^\\\"\\\\s]+\\\""
        "\\\"<str>\\\""
      ]
      [
        "'[^'\\\\s]+'"
        "'<str>'"
      ]
      [
        "\\\\s+"
        " "
      ]
      [
        "^ | $"
        ""
      ]
      [
        "^(?s)(.{160}).+$"
        "\${1}…"
      ]
    ]
    ++ [
      "delete_key(attributes, \"${key "message"}\") where ${selected} and ${message} == \"\""
      # What a person searches for in the logs or traces: the message up to
      # its first value, regex-safe (metacharacters match any character).
      "set(${search}, ${message}) where ${selected} and ${message} != nil"
    ]
    ++ map (pair: on search (builtins.elemAt pair 0) (builtins.elemAt pair 1)) [
      [
        "(?s)[<\\\"'].*$"
        ""
      ]
      [
        "[\\\\\\\\.^$|?*+()\\\\[\\\\]{}]"
        "."
      ]
      [
        "^(?s)(.{60}).+$"
        "\${1}"
      ]
      [
        "\\\\s+$"
        ""
      ]
    ]
    ++ [
      "delete_key(attributes, \"${key "search"}\") where ${selected} and ${search} == \"\""
      ''set(${a "issue"}, Substring(SHA1(Concat([${a "source"}, resource.attributes["service.name"], ${a "operation"}, ${a "type"}, ${message}], "|")), 0, 12)) where ${selected}''
    ];

  tags = lib.genAttrs [ "source" "operation" "error_type" "message" "search" "issue" ] (tag: [
    (key (if tag == "error_type" then "type" else tag))
  ]);

  metric = select: {
    inherit select;
    tags = {
      service = [ "service.name" ];
    }
    // tags;
  };
in
{
  name = "macro.error_tracking.events";

  spans =
    let
      selected = all spanSelection;
      status = key "status_message";
      exceptionType = key "exception_type";
      exceptionMessage = key "exception_message";
    in
    {
      selection = spanSelection;
      metric = metric "error_issue";
      # The tap keeps no status message or event of its own.
      tap = [ "set(${a "status_message"}, status.message) where ${selected} and status.message != \"\"" ];
      # In the span event context: the span's own conditions under `span.`.
      tapEvents =
        let
          onSpan = "span.status.code == STATUS_CODE_ERROR";
        in
        [
          ''set(span.attributes["${exceptionType}"], attributes["exception.type"]) where name == "exception" and ${onSpan} and IsString(attributes["exception.type"]) and attributes["exception.type"] != ""''
          ''set(span.attributes["${exceptionMessage}"], attributes["exception.message"]) where name == "exception" and ${onSpan} and IsString(attributes["exception.message"]) and attributes["exception.message"] != ""''
        ];
      carry = [
        status
        exceptionType
        exceptionMessage
        "error.type"
        "http.route"
        "http.response.status_code"
        "http.status_code"
        "messaging.destination.name"
      ];
      prepare = [
        "set(${a "source"}, \"span\") where ${selected}"
      ]
      ++ firstOf selected "message" [
        (fromAttr status)
        (fromAttr exceptionMessage)
      ]
      ++ firstOf selected "type" [
        (fromAttr exceptionType)
        (fromAttr "error.type")
        {
          value = ''Concat(["HTTP", String(attributes["http.response.status_code"])], " ")'';
          when = ''attributes["http.response.status_code"] != nil'';
        }
        {
          value = ''Concat(["HTTP", String(attributes["http.status_code"])], " ")'';
          when = ''attributes["http.status_code"] != nil'';
        }
      ]
      ++ firstOf selected "operation" [
        (fromAttr "http.route")
        (fromAttr "messaging.destination.name")
        {
          value = "name";
          when = "name != \"\"";
        }
      ]
      ++ normalise selected;
    };

  logs =
    let
      selected = all logSelection;
      body = key "body";
      details = [
        "error"
        "error.message"
        "exception.message"
      ];
      detail = ''cache["detail"]'';
    in
    {
      selection = logSelection;
      metric = metric "error_issue";
      # The tap keeps only known phrases of a body.
      tap = [ "set(${a "body"}, body) where ${selected} and IsString(body) and body != \"\"" ];
      carry = [
        body
        "exception.type"
        "error.type"
        "error.kind"
        "target"
        "code.namespace"
        "code.module.name"
      ]
      ++ details;
      prepare = [
        "set(${a "source"}, \"log\") where ${selected}"
      ]
      ++ map (name: "set(${detail}, ${attr name}) where ${selected} and ${nonEmpty name}") (
        lib.reverseList details
      )
      ++ [
        "set(${message}, ${attr body}) where ${selected} and ${nonEmpty body}"
        ''set(${message}, Concat([${message}, ${detail}], ": ")) where ${selected} and ${message} != nil and ${detail} != nil''
        "set(${message}, ${detail}) where ${selected} and ${message} == nil and ${detail} != nil"
      ]
      ++ firstOf selected "type" (
        map fromAttr [
          "exception.type"
          "error.type"
          "error.kind"
        ]
      )
      ++ firstOf selected "operation" (
        map fromAttr [
          "target"
          "code.namespace"
          "code.module.name"
        ]
      )
      ++ normalise selected;
    };

  # Mimir recording rules (macro.backends.mimir.ruleNamespaces), with the
  # labels of the events less `instance` and `job`:
  #
  # - `sum5m`: each issue's events per 5 minutes (one sample per 5 minutes),
  #   which the dashboard and the spike alert sum over their ranges. Each
  #   sample counts the 5 minutes ending a minute before it.
  # - `first_seen` and `last_seen`: when the issue was first and last counted,
  #   in seconds. Each reads its own last value back, so it carries on while
  #   the issue is quiet; an issue quiet for 30 days is forgotten (and is new
  #   again). If the ruler stops for an hour, first sightings restart.
  # - `started`: when the rules began counting; the new-issue alert waits a
  #   day, since every issue is new at first.
  # - `service_started`: when each service (by environment) first had spans
  #   in the span metrics, which count every span before sampling, errors or
  #   not. The new-issue alert also waits a day per service: a service that
  #   starts exporting finds its old errors new (2026-12-04, four prod
  #   services at once). Recorded only while the service has spans in the
  #   last hour and carried from the last 10 minutes, so a service back
  #   after an hour without spans (or a ruler stopped 10 minutes) starts
  #   again.
  #
  # All three keep only remembered issues: prod remembers at most 4000, every
  # other environment together 1000. An issue is remembered from its first
  # event while there is room, and until it is forgotten; once full, new issues
  # wait for room (an alert in error-tracking.nix says so at 90%). The set
  # changes only as issues are forgotten, so each recording metric holds about
  # that many series however many messages the normalisation misses; the raw
  # metric stops at Mimir's per-metric cap.
  rules =
    let
      events = "macro_error_tracking_events";
      sum5m = "macro:error_tracking_events:sum5m";
      lastSeen = "macro:error_tracking_issue:last_seen_timestamp_seconds";
      firstSeen = "macro:error_tracking_issue:first_seen_timestamp_seconds";
      started = "macro:error_tracking:started_timestamp_seconds";
      serviceStarted = "macro:error_tracking_service:started_timestamp_seconds";
      on = "on (deployment_environment, issue)";
      partitions = [
        {
          env = ''deployment_environment="prod"'';
          size = "4000";
        }
        {
          env = ''deployment_environment!="prod"'';
          size = "1000";
        }
      ];
      # Each issue in a partition's set and when it was last seen: the issues
      # seen in the last 30 days, then this round's new ones while there's
      # room. `last_seen` and `first_seen` both evaluate it, so they keep the
      # same issues without reading each other's round.
      remembered =
        { env, size }:
        let
          now = "max without (instance, job) (timestamp(${events}{${env}}))";
          kept = "(max_over_time(${lastSeen}{${env}}[1h]) > time() - 30 * 86400)";
          room = "scalar(${size} - (count(${kept}) or vector(0)))";
        in
        "((${now} and ${on} ${kept}) or ${kept} or topk(${room}, ${now} unless ${on} ${kept}))";
      forEach = f: map f partitions;
    in
    [
      {
        name = "error_tracking_counts";
        interval = "5m";
        rules = forEach (p: {
          record = sum5m;
          # Counted a minute late, for the issues `last_seen` has recorded by
          # then, so a count never outruns the set.
          expr = "sum without (instance, job) (sum_over_time(${events}{${p.env}}[5m] offset 1m)) and ${on} max_over_time(${lastSeen}{${p.env}}[6m])";
        });
      }
      {
        name = "error_tracking_issues";
        interval = "1m";
        rules =
          forEach (p: {
            record = lastSeen;
            expr = remembered p;
          })
          # Carried only while the issue's last sighting before this round is
          # within 30 days, so a returning forgotten issue starts again.
          ++ forEach (p: {
            record = firstSeen;
            expr = "((last_over_time(${firstSeen}{${p.env}}[1h]) and (max_over_time(${lastSeen}{${p.env}}[1h] offset 1m) > time() - 30 * 86400)) or min without (instance, job) (timestamp(${events}{${p.env}}))) and ${on} ${remembered p}";
          })
          ++ [
            {
              record = started;
              expr = "min_over_time(${started}[1h]) or vector(time())";
            }
            {
              record = serviceStarted;
              expr =
                let
                  spans = ''max by (deployment_environment, service) (present_over_time(traces_spanmetrics_calls_total{service!=""}[1h]))'';
                in
                "(last_over_time(${serviceStarted}[10m]) and on (deployment_environment, service) ${spans}) or (${spans} * 0 + time())";
            }
          ];
      }
    ];
}
