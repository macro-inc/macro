import { expect, test } from 'bun:test';
import type { Woke } from '@macro-inc/muppet/core/agent';
import type { Started } from '@macro-inc/muppet/utilities/boot';
import { patchesBooted } from '../../../events/handlers/patches.ts';
import {
  outcomeLine,
  patchesSection,
  statusCounts,
  verifyRequest,
} from '../boot.ts';
import type { BootPatches } from '../records.ts';

const booted = (
  patches: BootPatches['patches'],
  problem?: string
): BootPatches => ({
  at: '2026-12-02T12:00:00Z',
  mode: 'on',
  modules: '/image/node_modules',
  patches,
  ...(problem === undefined ? {} : { problem }),
});

const applied = {
  package: 'lib',
  version: '1.0.0',
  installed: '1.0.0',
  status: 'applied',
} as const;
const failed = {
  package: 'zod',
  version: '4.4.3',
  installed: '4.5.0',
  status: 'failed',
  reason: 'does not apply',
} as const;

test('the heartbeat hears only about patches that need the agent', () => {
  expect(patchesSection(undefined)).toBe('');
  expect(patchesSection(booted([applied]))).toBe('');
  const section = patchesSection(booted([applied, failed]));
  expect(section).toStartWith('## Your patches\n');
  expect(section).toContain('- zod@4.4.3: failed on 4.5.0 (does not apply)');
  expect(section).not.toContain('lib@1.0.0');
  expect(
    patchesSection(booted([], "patches/patches.json isn't JSON"))
  ).toContain("- patches/patches.json isn't JSON");
});

test('the update request names the version and every patch', () => {
  const request = verifyRequest('2.1.0', booted([applied, failed]));
  expect(request).toContain('You were just updated to 2.1.0');
  expect(request).toContain(outcomeLine(applied));
  expect(request).toContain(outcomeLine(failed));
  expect(statusCounts(booted([applied, failed, applied]))).toEqual({
    applied: 2,
    failed: 1,
  });
});

const started = (reason: Started['reason']): Started => ({
  bootId: 'boot-1',
  reason,
  startedAt: '2026-12-02T12:00:00Z',
  versions: { runtime: '2.1.0' },
});

const recorder = (status: BootPatches | undefined) => {
  const spans: Record<string, string | number | boolean>[] = [];
  const failures: string[] = [];
  const lines: unknown[] = [];
  const wakes: string[] = [];
  return {
    spans,
    failures,
    lines,
    wakes,
    context: {
      patches: { booted: async () => status },
      log: {
        event: async (_stream: string, entry: unknown) => {
          lines.push(entry);
        },
      },
      trace: async <Value>(
        _name: string,
        run: (span: {
          set: (key: string, value: string | number | boolean) => void;
          traceparent: () => undefined;
          fail: (category: string) => void;
        }) => Promise<Value>
      ) => {
        const attributes: Record<string, string | number | boolean> = {};
        spans.push(attributes);
        return run({
          set: (key, value) => {
            attributes[key] = value;
          },
          traceparent: () => undefined,
          fail: (category) => {
            failures.push(category);
          },
        });
      },
      wake: async (request: string): Promise<Woke> => {
        wakes.push(request);
        return { kind: 'done', reply: '' };
      },
    },
  };
};

test('each boot records its patches; only an update with patches wakes the agent', async () => {
  const restart = recorder(booted([applied, failed]));
  await patchesBooted(started('restart'), restart.context);
  expect(restart.spans).toEqual([
    {
      'agent.patches.mode': 'on',
      'agent.patches.count': 2,
      'agent.patches.applied': 1,
      'agent.patches.failed': 1,
    },
  ]);
  expect(restart.lines).toEqual([
    expect.objectContaining({
      line: 'patches: lib@1.0.0 applied, zod@4.4.3 failed',
    }),
  ]);
  expect(restart.wakes).toEqual([]);

  const update = recorder(booted([applied]));
  await patchesBooted(started('update'), update.context);
  expect(update.wakes).toHaveLength(1);
  expect(update.wakes[0]).toContain('You were just updated to 2.1.0');

  const none = recorder(booted([]));
  await patchesBooted(started('update'), none.context);
  expect(none.wakes).toEqual([]);

  const before = recorder(undefined);
  await patchesBooted(started('update'), before.context);
  expect(before.spans).toEqual([]);

  const broken = recorder(booted([], "the overlay couldn't be built: EACCES"));
  await patchesBooted(started('restart'), broken.context);
  expect(broken.failures).toEqual(['overlay-problem']);
});

test('an update wake that fails is said in the lifecycle log', async () => {
  const failing = recorder(booted([applied]));
  await patchesBooted(started('update'), {
    ...failing.context,
    wake: async (): Promise<Woke> => ({ kind: 'failed', error: 'budget' }),
  });
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(failing.lines).toContainEqual({
    boot: 'boot-1',
    patches_wake: 'failed',
  });
});
