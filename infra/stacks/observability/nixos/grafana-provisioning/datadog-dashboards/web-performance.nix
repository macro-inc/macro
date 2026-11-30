{ lib, l }:
let
  sel = ''deployment_environment="$env", app_platform=~"$platform", os_type=~"$os"'';
  m = name: "macro_web_${name}";
  # Worst 25 over the dashboard's range, as Datadog's `top(..., 25, 'mean')`.
  worst =
    q: by: metric: selector:
    "sort_desc(topk(25, ${l.deltaQuantile q "$__range" "${by}" metric selector}))";
  ranked = title: description: unit: target: dataLinks: {
    inherit
      title
      description
      unit
      dataLinks
      ;
    kind = "ranked";
    targets = [ target ];
    h = 12;
    status = derived;
  };
  derived = {
    data = "dev";
    fidelity = "same";
    note = "Same derived distribution from perf-class browser spans; prod with the browser's Grafana export.";
  };
  flowTraces = ''{resource.service.name="web-app" && resource.deployment.environment="$env" && name="''${__field.labels.resource_name}"}'';
  viewTraces = ''{resource.service.name="web-app" && resource.deployment.environment="$env" && span.route.id="''${__field.labels.route_id}"}'';
  # p75 and p95 of a response body's read time, linked to the spans
  # whose `attribute` (milliseconds) was slow.
  pair = title: metric: unit: attribute: {
    inherit title unit;
    links = [
      (l.traces "Slow response bodies" ''{resource.service.name="web-app" && resource.deployment.environment="$env" && span.${attribute} > 1000}'')
    ];
    dataLinks = [
      (l.traces "This platform's slow response bodies" ''{resource.service.name="web-app" && resource.deployment.environment="$env" && .app.platform="''${__field.labels.app_platform}" && span.${attribute} > 1000}'')
    ];
    targets = [
      (l.prom "p75 {{app_platform}}" (l.deltaQuantile "0.75" "$__interval" "app_platform" (m metric) sel))
      (l.prom "p95 {{app_platform}}" (l.deltaQuantile "0.95" "$__interval" "app_platform" (m metric) sel))
    ];
    interval = "5m";
    w = 12;
    status = derived;
  };
  byVersion = title: name: {
    inherit title;
    description = "From stored traces (Tempo), by app version, over the last 2 hours (Tempo answers trace metrics for at most 3). Stored traces are sampled, errors and slow ones kept, so this leans slow.";
    unit = "s";
    targets = [
      (l.traceqlMetrics ''{resource.service.name="web-app" && resource.deployment.environment="$env" && name="${name}"} | quantile_over_time(duration, .75) by (resource.service.version)'')
    ];
    timeFrom = "2h";
    w = 12;
    links = [
      (l.traces "Slowest ${name} traces" ''{resource.service.name="web-app" && resource.deployment.environment="$env" && name="${name}" && duration > 3s}'')
    ];
    status = {
      data = "dev";
      fidelity = "approx";
      note = "TraceQL metrics over sampled traces for Datadog's APM stats over every span; 2-hour window.";
    };
  };
in
{
  uid = "web-performance";
  title = "Web app performance";
  source = "dashboards/web-performance.ts";
  description = "Where the web and desktop app is slow: view loads, interactions, boot and navigation, phases, main-thread blocking, response bodies and heap, from perf-class browser spans (every perf span, before sampling). Click a bar for its traces.";
  variables = [
    (l.webEnvVariable (m "view_duration_seconds"))
    (l.labelVariable "platform" "Platform" (m "view_duration_seconds") "app_platform")
    (l.labelVariable "os" "OS" (m "view_duration_seconds") "os_type")
  ];
  links = [
    (l.traces "Slow views" ''{resource.service.name="web-app" && resource.deployment.environment="$env" && name=~"view[.].*" && duration > 3s}'')
  ];
  rows = [
    {
      title = "Slowest flows";
      panels = [
        (ranked "Views: p75 load (ms) by route" "View load time by route, p75 over the range." "s" (
          l.promInstant
            "{{route_id}}"
            (worst "0.75" "route_id" (m "view_duration_seconds") sel)
        ) [ (l.traces "This route's view loads" viewTraces) ])
        (ranked "Views: p95 load (ms) by route" "View load time by route, p95 over the range." "s" (
          l.promInstant
            "{{route_id}}"
            (worst "0.95" "route_id" (m "view_duration_seconds") sel)
        ) [ (l.traces "This route's view loads" viewTraces) ])
        (ranked "Interactions: p95 (ms) by name" "Successful interactions, p95 over the range." "ms" (
          l.promInstant
            "{{resource_name}}"
            (
              worst "0.95" "resource_name" (m "flow_elapsed_ms")
                ''${sel}, flow_kind="interaction", ui_outcome="success"''
            )
        ) [ (l.traces "This interaction's traces" flowTraces) ])
        (ranked "Flow volume by name" "Flows over the range, most first." "short"
          (l.promInstant "{{resource_name}}" "sort_desc(topk(25, ${
            l.deltaCount "$__range" "resource_name" (m "flow_elapsed_ms") sel
          }))")
          [ (l.traces "This flow's traces" flowTraces) ]
        )
      ];
    }
    {
      title = "Boot and navigation";
      panels = [
        {
          title = "app.boot p75 (ms) by platform and OS";
          unit = "ms";
          targets = [
            (l.prom "{{app_platform}} {{os_type}}" (
              l.deltaQuantile "0.75" "$__interval" "app_platform, os_type" (m "flow_elapsed_ms")
                ''${sel}, resource_name="app.boot", ui_outcome="success"''
            ))
          ];
          interval = "15m";
          w = 12;
          links = [
            (l.traces "Slow boots" ''{resource.service.name="web-app" && resource.deployment.environment="$env" && name="app.boot" && duration > 3s}'')
          ];
          status = derived;
        }
        {
          title = "navigation p75 (ms) by platform and OS";
          unit = "ms";
          targets = [
            (l.prom "{{app_platform}} {{os_type}}" (
              l.deltaQuantile "0.75" "$__interval" "app_platform, os_type" (m "flow_elapsed_ms")
                ''${sel}, resource_name="navigation", ui_outcome="success"''
            ))
          ];
          interval = "15m";
          w = 12;
          status = derived;
        }
        (byVersion "app.boot p75 (s) by app version" "app.boot")
        (byVersion "navigation p75 (s) by app version" "navigation")
      ];
    }
    {
      title = "Where the time goes";
      panels = [
        (
          ranked "Slowest phases: p95 (ms) by phase and root" "Phases of a flow, p95 over the range." "s" (
            l.promInstant
              "{{flow_root}} › {{resource_name}}"
              (worst "0.95" "resource_name, flow_root" (m "phase_duration_seconds") sel)
          ) [ (l.traces "This phase's traces" flowTraces) ]
          // {
            w = 12;
          }
        )
        (
          ranked "Main-thread blocking: p95 long-animation-frame ms by flow"
            "Long-animation-frame time inside each flow, p95 over the range."
            "ms"
            (l.promInstant "{{resource_name}}" (worst "0.95" "resource_name" (m "flow_blocking_ms") sel))
            [ (l.traces "This flow's traces" flowTraces) ]
          // {
            w = 12;
          }
        )
        {
          title = "Views p75 (ms) by OS";
          unit = "s";
          targets = [
            (l.prom "{{os_type}}" (
              l.deltaQuantile "0.75" "$__interval" "os_type" (m "view_duration_seconds") sel
            ))
          ];
          interval = "15m";
          w = 12;
          status = derived;
        }
        {
          title = "Typing: p95 event duration (ms) by surface";
          unit = "ms";
          targets = [
            (l.prom "{{typing_surface}}" (
              l.deltaQuantile "0.95" "$__interval" "typing_surface" (m "typing_event_duration_p95_ms") sel
            ))
          ];
          interval = "15m";
          w = 12;
          status = derived;
        }
      ];
    }
    {
      title = "Response bodies (headers to body read)";
      panels = [
        (pair "HTTP body p75 / p95 (ms) by platform" "http_body_ms" "ms" "http.body_ms")
        (pair "GraphQL body p75 / p95 (ms) by platform" "graphql_body_ms" "ms" "graphql.body_ms")
      ];
    }
    {
      title = "Runtime resources (visible tabs, ~60 s samples)";
      panels = [
        {
          title = "JS heap used p50 / p95 (bytes) by platform";
          unit = "bytes";
          targets = [
            (l.prom "p50 {{app_platform}}" (
              l.deltaQuantile "0.5" "$__interval" "app_platform" (m "runtime_js_heap_used_bytes") sel
            ))
            (l.prom "p95 {{app_platform}}" (
              l.deltaQuantile "0.95" "$__interval" "app_platform" (m "runtime_js_heap_used_bytes") sel
            ))
          ];
          interval = "15m";
          w = 12;
          status = derived;
        }
        {
          title = "Long-animation-frame blocking per sample p95 (ms) by platform";
          unit = "ms";
          targets = [
            (l.prom "{{app_platform}}" (
              l.deltaQuantile "0.95" "$__interval" "app_platform" (m "runtime_blocking_ms") sel
            ))
          ];
          interval = "15m";
          w = 12;
          status = derived;
        }
      ];
    }
  ];
}
