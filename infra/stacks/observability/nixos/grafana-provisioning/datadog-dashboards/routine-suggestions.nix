{ lib, l }:
let
  env = ''deployment_environment="$env"'';
  count = {
    data = "none";
    fidelity = "same";
    note = "Same derived count; no routine suggestion events in dev's logs this week.";
  };
  dist = {
    data = "none";
    fidelity = "same";
    note = "Same derived distribution; no events in dev's logs this week.";
  };
  events =
    event:
    ''{service_name="agent-harness-service", deployment_environment="$env"} | event="routine_suggestions.${event}"'';
  m = name: "macro_routine_suggestions_${name}";
  sum =
    by: name: selector:
    l.deltaSum "$__interval" by (m name) selector;
in
{
  uid = "routine-suggestions";
  title = "Routine suggestions";
  source = "monitors/routine-suggestions.ts";
  description = "Routine suggestion generations in agent-harness-service: outcomes, time to first suggestion, how many surfaces AI filled, which suggestions passed their checks, and which were saved or dismissed. Counted from every log event (derived metrics).";
  variables = [ (l.envVariable "macro_agent_harness_runtime_reattach") ];
  links = [ (l.logs "Generation events" (events "generation")) ];
  rows = [
    {
      title = "Generations";
      panels = [
        {
          title = "Generations by outcome";
          kind = "bars";
          targets = [ (l.prom "{{outcome}}" (sum "outcome" "generation" env)) ];
          interval = "5m";
          dataLinks = [
            (l.logs "These generations" "${events "generation"} | outcome=\"\${__field.labels.outcome}\"")
          ];
          status = count;
        }
        {
          title = "Fallback rate: generations with only Macro templates (failed / finished)";
          unit = "percentunit";
          targets = [
            (l.prom "fallback" "${sum "" "generation" ''${env}, outcome="failed"''} / ${
              sum "" "generation" ''${env}, outcome!="cancelled"''
            }")
          ];
          interval = "5m";
          status = count;
        }
        {
          title = "Time to first suggestion (s), p50 and p95";
          unit = "ms";
          targets = [
            (l.prom "p50" (l.deltaQuantile "0.5" "$__interval" "" (m "first_ms") env))
            (l.prom "p95" (l.deltaQuantile "0.95" "$__interval" "" (m "first_ms") env))
          ];
          interval = "5m";
          status = dist;
        }
        {
          title = "Generation duration (s) by outcome, p95";
          unit = "ms";
          targets = [
            (l.prom "{{outcome}}" (l.deltaQuantile "0.95" "$__interval" "outcome" (m "duration_ms") env))
          ];
          interval = "5m";
          w = 12;
          status = dist;
        }
        {
          title = "Surfaces AI filled per generation (of 9), median";
          targets = [
            (l.prom "median" (
              l.deltaQuantile "0.5" "$__interval" "" (m "surfaces_filled") ''${env}, outcome!="cancelled"''
            ))
          ];
          interval = "5m";
          w = 12;
          status = dist;
        }
      ];
    }
    {
      title = "Surfaces and suggestions";
      panels = [
        {
          title = "Per-surface fill: generations where AI suggested for the surface";
          unit = "percentunit";
          targets = [
            (l.prom "{{surface}}" "${
              sum "surface" "surface" ''${env}, filled="true"''
            } / ${sum "surface" "surface" env}")
          ];
          interval = "15m";
          w = 12;
          status = count;
        }
        {
          title = "Suggestions handed back by kind and result";
          kind = "bars";
          targets = [ (l.prom "{{kind}} ok={{ok}}" (sum "kind, ok" "suggested" env)) ];
          interval = "5m";
          w = 12;
          status = count;
        }
        {
          title = "Rejection rate by kind (failed checks / handed back)";
          unit = "percentunit";
          targets = [
            (l.prom "{{kind}}" "${
              sum "kind" "suggested" ''${env}, ok="false"''
            } / ${sum "kind" "suggested" env}")
          ];
          interval = "15m";
          status = count;
        }
        {
          title = "Kept suggestions by surface";
          kind = "bars";
          targets = [ (l.prom "{{surface}}" (sum "surface" "suggested" ''${env}, ok="true"'')) ];
          interval = "5m";
          status = count;
        }
        {
          title = "Rejected suggestions";
          kind = "logs";
          targets = [ (l.lokiStream ''${events "suggested"} | ok="false"'') ];
          status = {
            data = "none";
            fidelity = "same";
            note = "Same log events, by structured metadata.";
          };
        }
      ];
    }
    {
      title = "Saved and dismissed";
      panels = [
        {
          title = "Saved by surface, from and kind";
          kind = "bars";
          targets = [ (l.prom "{{surface}} {{from}} {{kind}}" (sum "surface, from, kind" "saved" env)) ];
          interval = "1h";
          status = count;
        }
        {
          title = "Dismissed by surface, from and kind";
          kind = "bars";
          targets = [ (l.prom "{{surface}} {{from}} {{kind}}" (sum "surface, from, kind" "dismissed" env)) ];
          interval = "1h";
          status = count;
        }
        {
          title = "Accept rate by from and kind (saved / saved + dismissed)";
          unit = "percentunit";
          targets = [
            (l.prom "{{from}} {{kind}}" "${sum "from, kind" "saved" env} / (${sum "from, kind" "saved" env} + ${
              sum "from, kind" "dismissed" env
            })")
          ];
          interval = "1h";
          status = count;
        }
      ];
    }
    {
      title = "Monitor windows";
      panels = [
        {
          title = "Routine suggestion generations failing";
          description = "Failed generations over the hour, against finished ones plus 20 (so a quiet hour doesn't fire). Critical above 10 %.";
          unit = "percentunit";
          targets = [
            (l.prom "failing" "${l.deltaSum "1h" "" (m "generation") ''${env}, outcome="failed"''} / (${
              l.deltaSum "1h" "" (m "generation") ''${env}, outcome!="cancelled"''
            } + 20)")
          ];
          thresholds.critical = 0.1;
          w = 24;
          status = count;
        }
      ];
    }
  ];
}
