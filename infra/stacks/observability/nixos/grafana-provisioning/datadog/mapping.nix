# MAPPING.md: every Datadog monitor in the files here, and its Grafana rules,
# queries and comparison so far. The observability cluster's flake renders it
# (`nix run .#render` in infra/k8s/observability/cluster) and its check fails
# when the committed copy differs.
{ lib }:
let
  datadog = import ./. { inherit lib; };
  inherit (datadog) files ported;
  inGrafana = monitor: (monitor.status or "ported") == "in-grafana";

  duration =
    seconds:
    if seconds == 0 then
      "0s"
    else if lib.mod seconds 3600 == 0 then
      "${toString (seconds / 3600)}h"
    else if lib.mod seconds 60 == 0 then
      "${toString (seconds / 60)}m"
    else
      "${toString seconds}s";

  routeText = {
    page = "pages";
    notify = "notifies";
    silent = "sends nothing";
  };

  datadogLink =
    monitor:
    if monitor.datadogId == null then
      "not deployed"
    else
      "[${toString monitor.datadogId}](${datadog.datadogUrl monitor.datadogId})";

  comparisonOf =
    monitor:
    monitor.comparison or (
      if monitor.datadogId == null then
        "Nothing to compare with: the monitor is in `infra/stacks/monitoring` but not deployed to Datadog."
      else
        "Not compared yet."
    );

  # Monitors in file order, each with its entries (one, or one per part).
  byMonitor =
    entries:
    map (name: builtins.filter (entry: entry.monitor == name) entries) (
      lib.unique (map (entry: entry.monitor) entries)
    );

  rules =
    entry:
    lib.concatMapStringsSep ", " (
      severity: "`${datadog.uid entry severity}` (${severity}, ${datadog.threshold entry severity})"
    ) (datadog.severities entry);

  input =
    entry: input:
    let
      delay = entry.delay or 0;
      before = input.endsBefore or 0;
    in
    "- `${input.id}`: ${
      if input.query.datasourceUid == "cloudwatch" then
        "${input.reducer or "last"} over ${duration (input.window or entry.window)}${
          lib.optionalString (before > 0) ", ending ${duration before} earlier"
        }"
      else
        "instant query"
    }${lib.optionalString (delay > 0) ", ${duration delay} late"}. ${input.query.text}";

  portedEntry =
    file: entry:
    let
      interval = datadog.intervalOf file entry;
    in
    lib.concatStringsSep "\n" (
      [
        "- Rules: ${rules entry}${
          lib.optionalString (interval != file.interval) ", in `${datadog.groupName file interval}`"
        }"
      ]
      ++ map (input entry) entry.inputs
      ++ [
        "- Value: `${entry.value or ("$" + (builtins.head entry.inputs).id)}`${
          {
            OK = "";
            Alerting = "; no data fires the critical rule";
            KeepLast = "; no data keeps the last state, and a missing series keeps its state for a day";
          }
          .${entry.noData or "OK"}
        }${
          lib.optionalString (entry ? recovery)
            "; it fires only while `${entry.recovery}` is past the threshold too (no value there keeps the state), and once firing it resolves only when both are back"
        }${
          lib.optionalString (entry ? known) "; while `${entry.known}` is false the rule keeps its state"
        }${
          lib.optionalString (entry ? resolve)
            "; once firing, a rule resolves only when the value is no longer ${
              lib.concatMapStringsSep ", or for warning " (
                severity: "${entry.comparator} ${builtins.toJSON entry.resolve.${severity}}"
              ) (datadog.severities entry)
            }, Datadog's recovery threshold"
        }."
        "- Translation: ${entry.translation}"
      ]
    );

  section =
    file: entries:
    let
      first = builtins.head entries;
      header = [
        "### `${first.monitor}`"
        ""
        "${first.name} · Datadog ${datadogLink first} · ${routeText.${first.route}} in Datadog"
        ""
      ];
    in
    lib.concatStringsSep "\n" (
      header
      ++ (
        if ported first then
          [
            "Comparison: ${comparisonOf first}"
            ""
          ]
          ++ (
            if first ? part then
              map (entry: "#### ${entry.part}\n\n${portedEntry file entry}\n") entries
            else
              [
                (portedEntry file first)
                ""
              ]
          )
        else if inGrafana first then
          [
            "Already a Grafana rule: ${
              lib.concatMapStringsSep ", " (uid: "`${uid}`") first.grafanaRules
            }. ${first.reason}"
            ""
          ]
          ++ lib.optionals (first ? comparison) [
            "Comparison: ${first.comparison}"
            ""
          ]
        else
          [
            "Not ported. ${first.reason}"
            ""
          ]
      )
    );

  allMonitors = lib.concatMap (file: byMonitor file.monitors) files;
  count = predicate: toString (builtins.length (builtins.filter predicate allMonitors));

  summaryRow =
    entries:
    let
      first = builtins.head entries;
      ruleCount = lib.foldl' (n: entry: n + builtins.length (datadog.severities entry)) 0 entries;
    in
    "| `${first.monitor}` | ${datadogLink first} | ${first.route} | ${
      if ported first then
        "ported, ${toString ruleCount} rule${lib.optionalString (ruleCount != 1) "s"}"
      else if inGrafana first then
        "already a Grafana rule"
      else
        "not ported"
    } |";
in
''
  # Datadog monitors in Grafana

  Generated from `infra/stacks/observability/nixos/grafana-provisioning/datadog/`
  by `nix run .#render` in `infra/k8s/observability/cluster`; edit those files.

  Datadog monitors from `infra/stacks/monitoring/monitors/`, by source file,
  and the Grafana alert rules each became; a monitor not listed is not ported
  yet. Ported rules run in shadow, in the folder
  `Datadog shadow` with the label `shadow=datadog`: they notify GoAlert's
  Notify service and never page, and a monitor that sends nothing in Datadog
  sends nothing here. A group switches over, paging or notifying as its
  Datadog monitors do, once its rules have fired when Datadog did.

  How a rule reads: each input is queried over its window, ending its delay
  before now (Datadog's evaluation delay), and reduced to one value per
  series; the value is computed from them, and the rule fires when it passes
  the threshold. Warning and critical are exclusive bands, except where a
  translation says the warning can fire while a critical holds. No datapoints
  never fires and resolves a firing rule, unless noted. Grafana ends a
  CloudWatch query on the next whole minute, so each CloudWatch input starts
  a minute later than its window says, to read exactly that window. Rule state history is in Loki,
  `{from="state-history", group=~"Datadog .*"} | json`.

  How a comparison reads: a replay evaluates the rule's queries as rendered
  once a minute against their history (CloudWatch's one-minute metrics, or
  Loki's logs as a range query with a one-minute step) and lines it up, group
  by group, with Datadog's alert events, from the state each Datadog group
  was in when the window opened. Episodes (a run of warning or critical
  minutes) match when they overlap within 10 minutes. The replay reads
  complete data on minute boundaries, which Grafana evaluating live doesn't,
  so a minute of lead or lag is within its error; a rule in a group that
  runs every five or fifteen minutes is still replayed every minute, so live
  it can start up to its interval later. Live is the rule running in
  Grafana.

  Of ${toString (builtins.length allMonitors)} monitors, ${
    count (entries: ported (builtins.head entries))
  } are ported, ${
    count (entries: inGrafana (builtins.head entries))
  } were Grafana rules already and ${
    count (entries: !(ported (builtins.head entries) || inGrafana (builtins.head entries)))
  } are not ported.

  | Monitor | Datadog | Route | Grafana |
  | --- | --- | --- | --- |
  ${lib.concatMapStringsSep "\n" summaryRow allMonitors}

  ${lib.concatMapStringsSep "\n" (
    file:
    let
      intervals = lib.unique (map (datadog.intervalOf file) (builtins.filter ported file.monitors));
    in
    "## `${file.source}`\n\n${
      if intervals == [ ] then
        "No rule group: none of its monitors listed here is ported."
      else
        "Rule group${lib.optionalString (builtins.length intervals > 1) "s"} ${
          lib.concatMapStringsSep ", " (
            interval: "`${datadog.groupName file interval}` (every ${interval})"
          ) intervals
        }."
    }\n\n"
    + lib.concatMapStringsSep "\n" (section file) (byMonitor file.monitors)
  ) files}''
