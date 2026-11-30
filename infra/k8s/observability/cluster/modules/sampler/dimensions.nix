# What the span metrics break a service down by, as Datadog's service pages
# do: the sampler's root transform sets these on each span (sampler.alloy
# `root`), its span metrics turn them into labels (`series`), and `unmark`
# deletes them before Tempo stores the trace. A sender's own `macro.apm.*`
# attributes are dropped first.
#
# - `endpoint`: what the span serves or calls. A served request is its method
#   and route ("GET /dss/items/{id}"), a call its method and URL template, a
#   message its queue or topic; anything else, an internal span included, its
#   name. A span that may carry a URL (and has no route or template) gets its
#   method alone, so ids in a path never become series.
# - `peer`: who a call or message goes to: `peer.service`, else the database
#   (system and name), the messaging system, `server.address`, the URL's host,
#   or the span's name.
# - `http_response_status_code`: of a served request or a call, by either
#   HTTP convention. Span status ERROR is not a 5xx: a Rust server span is
#   ERROR on any `error!` inside it.
#
# Local stacks and CI keep the service-level series only: a developer's
# machine would multiply every endpoint.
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
  # Scheme and host of an absolute URL.
  host =
    name: ''ExtractPatterns(${attr name}, "^[a-zA-Z][a-zA-Z0-9+.-]*://(?P<host>[^/:?#]+)")["host"]'';
  set =
    target: value: conditions:
    "set(${apm target}, ${value}) where ${lib.concatStringsSep " and " conditions}";
  joined = a: b: ''Concat([${a}, ${b}], " ")'';
in
{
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
      (unset "endpoint")
      (unset "url")
    ])
    (set "endpoint" (apm "method") [
      on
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
    (set "peer" (attr "server.address") [
      on
      outbound
      (unset "peer")
    ])
    (set "peer" (host "url.full") [
      on
      outbound
      (unset "peer")
      (has "url.full")
    ])
    (set "peer" (host "http.url") [
      on
      outbound
      (unset "peer")
      (has "http.url")
    ])
    (set "peer" "name" [
      on
      outbound
      (unset "peer")
      (unset "url")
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
  ];

  # The span attribute each label comes from.
  labels = {
    endpoint = "macro.apm.endpoint";
    peer = "macro.apm.peer";
    "http.response.status_code" = "macro.apm.status";
  };
}
