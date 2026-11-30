# What the span metrics break a service down by, as Datadog's service pages
# do: the sampler's root transform sets these on each span (sampler.alloy
# `root`), its span metrics turn them into labels (`series`), and `unmark`
# deletes them before Tempo stores the trace. A sender's own `macro.apm.*`
# attributes, on the span or its resource, are dropped first.
#
# - `endpoint`: what a span serves or calls. A served request is its method
#   and route ("GET /dss/items/{id}"), a call its method and URL template, a
#   message its queue or topic; anything else its name. An internal span's
#   name is its `operation`, counted in a family of its own
#   (`traces_operations_*`). A span that may carry a URL (and has no route or
#   template) gets its method alone, and a name with a `/` in it is never
#   used, so paths never become series.
# - `peer`: who a call or message goes to: `peer.service`, else the database
#   (system and name), the messaging system, or the host it calls. A host is
#   kept whole under macro.com and cut to its last two labels elsewhere, so a
#   tenant's or a user's own host never becomes a series; an IP is `{ip}`.
#   Else the span's name.
# - `http_response_status_code`: of a served request or a call, by either
#   HTTP convention. Span status ERROR is not a 5xx: a Rust server span is
#   ERROR on any `error!` inside it.
#
# Ids left in a name or host (a UUID, 12 or more hex digits, 4 or more
# digits) become `{id}`. Local stacks and CI keep the service-level series
# only: a developer's machine would multiply every endpoint.
{ lib }:
let
  attr = name: ''attributes["${name}"]'';
  apm = name: attr "macro.apm.${name}";
  on = "${apm "on"} == true";
  unset = name: "${apm name} == nil";
  has = name: "${attr name} != nil";
  outbound = "(kind == SPAN_KIND_CLIENT or kind == SPAN_KIND_PRODUCER or kind == SPAN_KIND_CONSUMER)";
  messaging = "(kind == SPAN_KIND_PRODUCER or kind == SPAN_KIND_CONSUMER)";
  localOrCi = key: ''IsMatch(${key}["deployment.environment"], "^(ci|local)$")'';
  pathless = ''not IsMatch(name, "/")'';
  # The host of an absolute URL, without any user info (`\x40` is `@`, which
  # default.nix reserves for placeholders).
  urlHost =
    name:
    ''ExtractPatterns(${attr name}, "^[a-zA-Z][a-zA-Z0-9+.-]*://(?:[^\\x40/?#]*\\x40)?(?P<host>[^/:?#]+)")["host"]'';
  set =
    target: value: conditions:
    "set(${apm target}, ${value}) where ${lib.concatStringsSep " and " conditions}";
  joined = a: b: ''Concat([${a}, ${b}], " ")'';
  ids = target: [
    ''replace_pattern(${apm target}, "[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}", "{id}")''
    ''replace_pattern(${apm target}, "[0-9a-fA-F]{12,}", "{id}")''
    ''replace_pattern(${apm target}, "[0-9]{4,}", "{id}")''
  ];
in
{
  # Span context.
  statements = [
    ''delete_matching_keys(attributes, "^macro\\.apm\\.")''
    "set(${apm "on"}, true) where not (${localOrCi "resource.attributes"} or ${localOrCi "attributes"})"
    (set "method" (attr "http.request.method") [ on ])
    (set "method" (attr "http.method") [
      on
      (unset "method")
    ])
    (set "url" "true" [
      on
      "(${has "http.url"} or ${has "url.full"} or ${has "url.path"} or ${has "http.target"})"
    ])

    (set "operation" "name" [
      on
      "kind == SPAN_KIND_INTERNAL"
      pathless
    ])
    (set "endpoint" (joined (apm "method") (attr "http.route")) [
      on
      "kind == SPAN_KIND_SERVER"
      (has "http.route")
      "${apm "method"} != nil"
    ])
    (set "endpoint" (attr "http.route") [
      on
      "kind == SPAN_KIND_SERVER"
      (has "http.route")
      (unset "endpoint")
    ])
    (set "endpoint" (joined (apm "method") (attr "url.template")) [
      on
      "kind == SPAN_KIND_CLIENT"
      (has "url.template")
      "${apm "method"} != nil"
    ])
    (set "endpoint" (attr "messaging.destination.name") [
      on
      messaging
      (has "messaging.destination.name")
    ])
    (set "endpoint" "name" [
      on
      "kind != SPAN_KIND_INTERNAL"
      (unset "endpoint")
      (unset "url")
      pathless
    ])
    (set "endpoint" (apm "method") [
      on
      "kind != SPAN_KIND_INTERNAL"
      (unset "endpoint")
    ])

    (set "peer" (attr "peer.service") [
      on
      outbound
    ])
    (set "peer" (joined (attr "db.system") (attr "db.name")) [
      on
      outbound
      (unset "peer")
      (has "db.system")
      (has "db.name")
    ])
    (set "peer" (attr "db.system") [
      on
      outbound
      (unset "peer")
    ])
    (set "peer" (attr "messaging.system") [
      on
      outbound
      (unset "peer")
    ])
    (set "host" (attr "server.address") [
      on
      outbound
      (unset "peer")
    ])
    (set "host" (urlHost "url.full") [
      on
      outbound
      (unset "peer")
      (unset "host")
      (has "url.full")
    ])
    (set "host" (urlHost "http.url") [
      on
      outbound
      (unset "peer")
      (unset "host")
      (has "http.url")
    ])
    (set "peer" ''"{ip}"'' [
      on
      (unset "peer")
      ''IsMatch(${apm "host"}, "^[0-9.]+$|:")''
    ])
    (set "peer" (apm "host") [
      on
      (unset "peer")
      ''IsMatch(${apm "host"}, "(^|\\.)macro\\.com$|^localhost$")''
    ])
    (set "peer" ''ExtractPatterns(${apm "host"}, "(?P<domain>[^.]+\\.[^.]+)$")["domain"]'' [
      on
      (unset "peer")
      "${apm "host"} != nil"
    ])
    (set "peer" (apm "host") [
      on
      (unset "peer")
    ])
    (set "peer" "name" [
      on
      outbound
      (unset "peer")
      (unset "url")
      pathless
    ])

    (set "status" (attr "http.response.status_code") [
      on
      "(kind == SPAN_KIND_SERVER or kind == SPAN_KIND_CLIENT)"
    ])
    (set "status" (attr "http.status_code") [
      on
      "(kind == SPAN_KIND_SERVER or kind == SPAN_KIND_CLIENT)"
      (unset "status")
    ])
  ]
  ++ ids "endpoint"
  ++ ids "operation"
  ++ ids "peer";

  # The span attributes each family's connector counts by.
  dimensions = {
    all = [
      "macro.apm.endpoint"
      "macro.apm.peer"
      "macro.apm.status"
    ];
    operations = [ "macro.apm.operation" ];
  };

  # The label each of them becomes.
  labels = {
    "macro.apm.endpoint" = "endpoint";
    "macro.apm.operation" = "endpoint";
    "macro.apm.peer" = "peer";
    "macro.apm.status" = "http.response.status_code";
  };
}
