import type {
  Attribute,
  Attributes,
  Span,
  TraceContext,
} from '@macro-inc/observability';
import * as Layer from 'effect/Layer';
import { DriveTelemetry } from '../context/drive-services';

/** A span that remembers what Drive recorded on it. */
export class RecordingSpan implements Span {
  readonly attributes: Record<string, Attribute> = {};
  readonly errors: unknown[] = [];
  readonly children: RecordingSpan[] = [];
  ended = false;
  constructor(
    readonly name: string,
    /** The trace the span was started under, when a test names one. */
    readonly parent?: string
  ) {}
  span<T>(name: string, operation: (span: Span) => Promise<T>): Promise<T>;
  span(name: string): Span;
  span<T>(
    name: string,
    operation?: (span: Span) => Promise<T>
  ): Span | Promise<T> {
    const child = new RecordingSpan(name, this.name);
    this.children.push(child);
    if (!operation) return child;
    return operation(child).finally(() => child.end());
  }
  run<T>(operation: () => T): T {
    return operation();
  }
  setAttr(name: string, value: Attribute) {
    this.attributes[name] = value;
  }
  event(_name: string, _attributes?: Attributes) {}
  error(error: unknown) {
    this.errors.push(error);
  }
  traceparent() {
    return undefined;
  }
  injectTraceHeaders() {}
  end() {
    this.ended = true;
  }
}

/** The name of a span a test recorded, if it is one. */
export const spanName = (span: Span | TraceContext | undefined) =>
  span instanceof RecordingSpan ? span.name : undefined;

/**
 * Drive's telemetry in memory: every interaction and span it starts, and the
 * trace `captureContext` hands out, which a test can move along.
 */
export function recordingTelemetry() {
  const interactions: RecordingSpan[] = [];
  const spans: RecordingSpan[] = [];
  let current = 'first';
  const layer = Layer.succeed(DriveTelemetry, {
    beginInteraction: (name, attributes) => {
      const span = new RecordingSpan(name);
      for (const [key, value] of Object.entries(attributes)) {
        span.setAttr(key, value);
      }
      interactions.push(span);
      return { span, end: () => span.end() };
    },
    captureContext: () => new RecordingSpan(current),
    startSpan: (name, parent) => {
      const span = new RecordingSpan(name, spanName(parent));
      spans.push(span);
      return span;
    },
  });
  return {
    layer,
    interactions,
    spans,
    /** Makes `trace` the one later reads are asked under. */
    moveTo: (trace: string) => {
      current = trace;
    },
  };
}
