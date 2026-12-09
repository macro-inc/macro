import type { LocalSpan } from '@macro-inc/observability/web';
import { z } from 'zod';

export const TRACES_SOURCE = 'traces';

const attributesSchema = z.record(
  z.string(),
  z.union([
    z.string(),
    z.number(),
    z.boolean(),
    z.array(z.union([z.string(), z.number(), z.boolean(), z.null()])),
  ])
);

/** The data of a `span` event: the span as the tracing provider reported it. */
export const spanSchema = z.object({
  name: z.string(),
  traceId: z.string(),
  spanId: z.string(),
  parentSpanId: z.string().optional(),
  startMs: z.number(),
  durationMs: z.number(),
  status: z.enum(['unset', 'ok', 'error']),
  attributes: attributesSchema,
  events: z.array(
    z.object({
      name: z.string(),
      atMs: z.number(),
      attributes: attributesSchema,
    })
  ),
}) satisfies z.ZodType<LocalSpan>;

export const tracesSnapshotSchema = z.object({
  /** Whether this page sends its spans to the collector. */
  exportOn: z.boolean(),
  /** Per sampling class: the share of users kept, and whether this user is. */
  sampling: z.record(
    z.string(),
    z.object({ rate: z.number(), kept: z.boolean() })
  ),
});

export type TracesSnapshot = z.infer<typeof tracesSnapshotSchema>;

export type Trace = {
  traceId: string;
  /** The name of the root span, or of the earliest span until the root ends. */
  name: string;
  startMs: number;
  durationMs: number;
  failed: boolean;
  /** In the order they ended. */
  spans: LocalSpan[];
};

export type WaterfallRow = { span: LocalSpan; depth: number };

/**
 * The spans of one trace as a tree, walked depth first: each span, then its
 * children by start. A span whose parent is not among them is a root: the
 * parent can be in another service, or not ended yet.
 */
export function waterfallRows(spans: LocalSpan[]): WaterfallRow[] {
  const ids = new Set(spans.map((span) => span.spanId));
  const children = new Map<string | undefined, LocalSpan[]>();
  for (const span of [...spans].sort((a, b) => a.startMs - b.startMs)) {
    const parent =
      span.parentSpanId !== undefined && ids.has(span.parentSpanId)
        ? span.parentSpanId
        : undefined;
    const siblings = children.get(parent);
    if (siblings) siblings.push(span);
    else children.set(parent, [span]);
  }
  const rows: WaterfallRow[] = [];
  const walk = (parent: string | undefined, depth: number) => {
    for (const span of children.get(parent) ?? []) {
      rows.push({ span, depth });
      walk(span.spanId, depth + 1);
    }
  };
  walk(undefined, 0);
  return rows;
}

/** Groups spans by trace id. The trace that started last comes first. */
export function groupTraces(spans: LocalSpan[]): Trace[] {
  const groups = new Map<string, LocalSpan[]>();
  for (const span of spans) {
    const group = groups.get(span.traceId);
    if (group) group.push(span);
    else groups.set(span.traceId, [span]);
  }
  return Array.from(groups, ([traceId, group]) => {
    const startMs = Math.min(...group.map((span) => span.startMs));
    const endMs = Math.max(
      ...group.map((span) => span.startMs + span.durationMs)
    );
    return {
      traceId,
      name: waterfallRows(group)[0]?.span.name ?? group[0].name,
      startMs,
      durationMs: endMs - startMs,
      failed: group.some((span) => span.status === 'error'),
      spans: group,
    };
  }).sort((a, b) => b.startMs - a.startMs);
}

/** `12.3 ms` under a second, `1.23 s` from there. */
export function formatMs(ms: number): string {
  return ms < 1000
    ? `${Number(ms.toFixed(1))} ms`
    : `${(ms / 1000).toFixed(2)} s`;
}
