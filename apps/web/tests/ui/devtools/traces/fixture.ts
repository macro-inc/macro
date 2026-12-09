import type { LocalSpan } from '@macro-inc/observability/web';
import type { DevtoolsEvent } from '../../../../src/lib/devtools';
import type { DevtoolsFixture } from '../fake-client';

export const VIEW_TRACE = '11111111111111111111111111111111';
export const WRITE_TRACE = '22222222222222222222222222222222';
const START = 1_700_000_000_000;

/** A span of the fixture: `startMs` counts from the start of the view trace. */
function span(
  name: string,
  spanId: string,
  startMs: number,
  durationMs: number,
  rest: Partial<LocalSpan> = {}
): LocalSpan {
  return {
    name,
    traceId: VIEW_TRACE,
    spanId,
    startMs: START + startMs,
    durationMs,
    status: 'unset',
    attributes: {},
    events: [],
    ...rest,
  };
}

/** The `span` event with this `seq`, as the tracing provider reports one. */
export function spanEvent(seq: number, data: LocalSpan): DevtoolsEvent {
  return {
    seq,
    at: START + seq,
    source: 'traces',
    level: 'info',
    name: 'span',
    data,
  };
}

/**
 * Two traces. A view load of 100 ms whose spans end children first, as real
 * spans do: `view.document` > `doc.load` > `doc.parse`, and a request beside
 * `doc.load`. Then a later trace of one failed span.
 */
const SPANS: LocalSpan[] = [
  span('doc.parse', 'c1', 12, 8, { parentSpanId: 'b1' }),
  span('doc.load', 'b1', 10, 25, {
    parentSpanId: 'a1',
    attributes: { 'doc.bytes': 512, 'doc.kind': 'md' },
    events: [
      { name: 'doc.parsed', atMs: START + 20, attributes: { blocks: 3 } },
    ],
  }),
  span('http GET /documents', 'b2', 40, 50, { parentSpanId: 'a1' }),
  span('view.document', 'a1', 0, 100),
  span('cache.write', 'd1', 500, 4, { traceId: WRITE_TRACE, status: 'error' }),
];

/** A span that ends later in the `cache.write` trace. */
export const LATE_SPAN = span('cache.flush', 'd2', 501, 2, {
  traceId: WRITE_TRACE,
  parentSpanId: 'd1',
});

export default {
  id: 'traces',
  title: 'Traces',
  snapshot: {
    exportOn: true,
    sampling: {
      always: { rate: 1, kept: true },
      perf: { rate: 0.05, kept: false },
    },
  },
  events: SPANS.map((data, index) => spanEvent(index + 1, data)),
  actions: { clear: () => null },
} satisfies DevtoolsFixture;
