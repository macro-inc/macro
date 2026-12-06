import { Telemetry } from '@macro-inc/observability';
import { StackContextManager } from '@macro-inc/observability/web';
import { context, trace } from '@opentelemetry/api';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  type ReadableSpan,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import { afterEach, beforeAll, expect, it, vi } from 'vitest';
import type { PptxRequest, PptxResponse, WorkerTiming } from './protocol';
import type { EditOp } from './types';

context.setGlobalContextManager(new StackContextManager().enable());
const exporter = new InMemorySpanExporter();
trace.setGlobalTracerProvider(
  new BasicTracerProvider({
    spanProcessors: [new SimpleSpanProcessor(exporter)],
  })
);

const BITMAP: ImageBitmap = { width: 800, height: 450, close: () => {} };

const TIMING: WorkerTiming = {
  receivedAt: 1_700_000_000_000,
  startedAt: 1_700_000_000_040,
  finishedAt: 1_700_000_000_100,
};

/** Answers every request the way the engine worker would, with fixed timing. */
class FakeWorker extends EventTarget {
  static answer: (request: PptxRequest) => PptxResponse;

  static refuse = false;

  postMessage(request: PptxRequest) {
    if (FakeWorker.refuse)
      throw new DOMException('could not clone', 'DataCloneError');
    queueMicrotask(() =>
      this.dispatchEvent(
        new MessageEvent('message', {
          data: { ...FakeWorker.answer(request), timing: TIMING },
        })
      )
    );
  }
}

vi.stubGlobal('Worker', FakeWorker);
const client = await import('./client');

beforeAll(() =>
  Telemetry.init({
    serviceName: 'test',
    environment: 'test',
    enabled: async () => true,
  })
);
afterEach(() => exporter.reset());

const byName = (name: string): ReadableSpan => {
  const span = exporter.getFinishedSpans().find((s) => s.name === name);
  if (!span) throw new Error(`no ${name} span`);
  return span;
};

const millis = ([seconds, nanos]: [number, number]) =>
  seconds * 1000 + nanos / 1e6;

it('traces a render under its caller, with the worker part as a backdated child', async () => {
  FakeWorker.answer = (request) => ({
    id: request.id,
    ok: true,
    kind: 'render',
    bitmap: BITMAP,
    millis: 60,
  });
  const caller = Telemetry.span('caller');
  await caller.run(() =>
    client.renderSlide('deck-1', 2, 799.6, {
      purpose: 'thumbnail',
      cache: 'stale',
    })
  );
  caller.end();

  const render = byName('pptx.render');
  const worker = byName('pptx.worker');
  expect(render.parentSpanContext?.spanId).toBe(
    byName('caller').spanContext().spanId
  );
  expect(worker.parentSpanContext?.spanId).toBe(render.spanContext().spanId);
  expect(worker.spanContext().traceId).toBe(
    byName('caller').spanContext().traceId
  );
  expect(millis(worker.startTime)).toBe(TIMING.startedAt);
  expect(millis(worker.endTime)).toBe(TIMING.finishedAt);
  expect(render.attributes).toMatchObject({
    'pptx.doc_key': 'deck-1',
    'pptx.slide_index': 2,
    'pptx.render.width': 800,
    'pptx.render.kind': 'slide',
    'pptx.render.purpose': 'thumbnail',
    'pptx.render.cache': 'stale',
    'pptx.worker.queue_ms': 40,
    'pptx.worker.execute_ms': 60,
  });
});

it('records an edit batch by counts and op kinds, never its text', async () => {
  FakeWorker.answer = (request) => ({
    id: request.id,
    ok: true,
    kind: 'edit',
    result: null,
    history: { canUndo: true, canRedo: false },
  });
  const target = { slide: 0, shape: 4 };
  const ops: EditOp[] = [
    {
      op: 'insertText',
      at: { paragraph: 0, offset: 0 },
      text: 'secret',
      ...target,
    },
    { op: 'setText', text: 'also secret', ...target },
    { op: 'insertText', at: { paragraph: 0, offset: 6 }, text: '!', ...target },
  ];
  await client.applyEdits('deck-1', ops, 'type:7:4:');

  const apply = byName('pptx.apply');
  expect(apply.attributes).toMatchObject({
    'pptx.apply.op_count': 3,
    'pptx.apply.op_kinds': 'insertText,setText',
    'pptx.apply.grouped': true,
    'pptx.apply.group_kind': 'type',
  });
  expect(JSON.stringify(apply.attributes)).not.toContain('secret');
  expect(byName('pptx.worker').parentSpanContext?.spanId).toBe(
    apply.spanContext().spanId
  );
});

it('marks the request and its worker part failed when the engine rejects it', async () => {
  FakeWorker.answer = (request) => ({
    id: request.id,
    ok: false,
    error: 'bad presentation',
  });
  await expect(
    client.openPresentation('deck-2', new ArrayBuffer(16))
  ).rejects.toThrow('bad presentation');

  const open = byName('pptx.engine.open');
  expect(open.status.code).toBe(2);
  expect(byName('pptx.worker').status.code).toBe(2);
  expect(open.attributes).toMatchObject({
    'pptx.open.source': 'bytes',
    'pptx.bytes': 16,
  });
});

it('ends the request span when the request cannot be posted', async () => {
  FakeWorker.refuse = true;
  try {
    await expect(client.renderSlide('deck-3', 0, 100)).rejects.toThrow(
      'could not clone'
    );
  } finally {
    FakeWorker.refuse = false;
  }
  expect(byName('pptx.render').status.code).toBe(2);
});

it('leaves frequent lookups untraced', async () => {
  FakeWorker.answer = (request) => ({
    id: request.id,
    ok: true,
    kind: 'textLayout',
    layout: null,
  });
  await client.getTextLayout('deck-1', 0, 4);
  expect(exporter.getFinishedSpans()).toHaveLength(0);
});
