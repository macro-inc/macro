/**
 * Spans for PPTX engine requests. The worker exports nothing itself: it
 * stamps each answer with its timing, and the page records the worker's part
 * as a child of the request's span (`pptx.worker`), so one trace shows the
 * caller, the queue wait in the worker, and the engine's execution.
 */

import type { Attributes } from '@macro-inc/observability';
import { type Span, Telemetry } from '@macro-inc/observability';
import type { WorkerTiming } from './protocol';
import type { EditOp } from './types';

/** How a request is traced; requests without one are not. */
export interface RequestTrace {
  name: string;
  /** `perf` for frequent work timed for latency; unset for rare work. */
  sampling?: 'perf';
  attributes?: Attributes;
  /** Parent span; the active context when unset. */
  parent?: Span;
}

/** Who asked for a render, and whether a cache missed or was stale. */
export interface RenderTrace {
  purpose: 'stage' | 'thumbnail' | 'show' | 'export' | 'other';
  cache?: 'miss' | 'stale';
}

/** Starts a request's span, synchronously in the caller's context. */
export function startRequestSpan(trace: RequestTrace): Span {
  const start = () =>
    Telemetry.span(trace.name, {
      sampling: trace.sampling,
      attributes: trace.attributes,
    });
  return trace.parent ? trace.parent.run(start) : start();
}

/** Records the worker's part of a request and ends its span. */
export function endRequestSpan(
  span: Span,
  trace: RequestTrace,
  timing: WorkerTiming | undefined,
  error?: unknown
): void {
  if (timing) {
    span.setAttr(
      'pptx.worker.queue_ms',
      Math.max(0, timing.startedAt - timing.receivedAt)
    );
    span.setAttr(
      'pptx.worker.execute_ms',
      Math.max(0, timing.finishedAt - timing.startedAt)
    );
    const worker = span.run(() =>
      Telemetry.span('pptx.worker', {
        sampling: trace.sampling,
        startTime: timing.startedAt,
      })
    );
    if (error !== undefined) worker.error(error);
    worker.end(timing.finishedAt);
  }
  if (error !== undefined) span.error(error);
  span.end();
}

/** Attributes of an edit batch: counts and op kinds, never their content. */
export function applyAttributes(ops: EditOp[], group?: string): Attributes {
  return {
    'pptx.apply.op_count': ops.length,
    'pptx.apply.op_kinds': [...new Set(ops.map((o) => o.op))].sort().join(','),
    'pptx.apply.grouped': group !== undefined,
    // Groups are `<kind>:<ids…>`; the kind is enough to tell bursts apart.
    ...(group !== undefined && {
      'pptx.apply.group_kind': group.split(':', 1)[0] ?? '',
    }),
  };
}

export function renderAttributes(
  index: number,
  width: number,
  render: RenderTrace | undefined
): Attributes {
  return {
    'pptx.slide_index': index,
    'pptx.render.width': width,
    'pptx.render.purpose': render?.purpose ?? 'other',
    ...(render?.cache && { 'pptx.render.cache': render.cache }),
  };
}
