# Observability

`Telemetry.init` shares tracing, logs, runtime identity and sampling decisions.
Native startup can register immediately and resolve recording settings and
collector URLs asynchronously.

Sampling is per class and generic: the application passes
`sampling: Record<Class, number>` and a `samplingKey`, and registers its class
names by augmenting `TelemetryRegister`. At enablement each class is kept when
`hash(samplingKey() + class) < rate`; explicit recordings keep every class.
`Telemetry.span(name, { sampling })` puts a span in a class. A span joins its
parent's trace when that trace is exported; otherwise a phase (`span.span`) is
dropped with it, and any other span starts its own trace when its class is
kept (a span without a class always is) and is dropped when it is not. Spans
buffered before enablement are placed at export, moving those that leave a
dropped trace to a new trace id. Every span in a classed trace is exported with
`macro.sampling.class` and `macro.sampling.rate`.

Browser runtimes can supply `exportFetch` independently of their authenticated
application transport. The web app uses its captured webview fetch with omitted
credentials for both trace and log exports, including collectors discovered during
native startup. Collector CORS rules apply; rejected exports never fall back to
the native cookie jar.

The pinned OTLP exporter-base patch adds explicit fetch injection to its browser
transport. It preserves the upstream serializers, retry, timeout, batching and
keepalive rules. The injected fetch takes precedence over global fetch discovery.

`Telemetry.recordAnonymousSample` records a detached browser point observation.
Its resource allowlist is service name, environment, release version, and app
runtime. It skips runtime span enrichment and uses a separate OTLP request
with credentials and the page referrer omitted. It uses the configured
collector transport, which still sees network metadata such as source IP.
Callers provide identity-free attributes and bound their sampling.
Observations before the browser exporter is ready or without provider support
are dropped.

`createWebTracingProvider` takes an optional `onSpanEnd(span: LocalSpan)` in
its config, for a reader inside the app; the web app's devtools uses it to show
traces. `LocalSpan` (from `@macro-inc/observability/web`) is plain JSON: name,
ids, start and duration in milliseconds, status, attributes and events. The hook
runs whether or not export is on, and gets each span as it is exported: under
the trace id sampling placed it in, and never a span that sampling dropped or
an anonymous sample. With export off every configured class is dropped, so it
then gets only spans without a class. A span that ends before the classes are
decided is passed at the decision. The attributes leave out the user id. The
hook runs inside `span.end()`: keep it cheap and never throw. Pass
`spanEndWanted` beside it so that a span end builds nothing while no reader
wants spans.

An error that knows its own cause implements `AttributedError`: its
`telemetryAttributes` (a reason, a code) go on the log `Telemetry.error` writes
for it, under the reporter's attributes, so a fire-and-forget `surface` still
says where it was reported. They follow the same rule as any log attribute:
opaque values, never content, personal data or secrets.

Node and Bun processes, such as agent teammates, use `createNodeTracingProvider`
from `@macro-inc/observability/node` as their `tracingProvider`. It registers an
async context manager, so a span's context follows its awaits, and exports to
`tracesUrl`. A span hands on its trace context only after enablement settles:
await `Telemetry.flush()` once after `Telemetry.init` before relying on
`span.traceparent()`.

Run `bun run test` and `bun run type-check` here. `bun run test:browser` exercises
the real browser exporters against a local CORS collector, including startup
recordings, trace/log delivery, retries, cookie omission and CORS refusal. Set
`PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` to an installed Chrome if needed.
