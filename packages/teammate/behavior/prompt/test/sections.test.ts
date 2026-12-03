import { expect, test } from 'bun:test';
import type { Agent } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import { simple } from '@macro-inc/muppet/runtimes/simple';
import { sectionsInOrder } from '../../events/handlers/prompt.ts';

test('sections end the system prompt in their order, and a failing one costs only its own text', async () => {
  const prompts: string[] = [];
  const failures: unknown[] = [];
  const first = Promise.withResolvers<void>();
  const agent: Agent = {
    wake: async ({ systemPrompt }) => {
      prompts.push(systemPrompt);
      return { kind: 'done', reply: '' };
    },
  };
  const wakes = async function* () {
    yield 'Reply to the owner';
  };

  await behavior()
    .decorate({ agent })
    .use(
      sectionsInOrder([
        // Finishes last, after the second has added its text.
        async ({ add }) => {
          await first.promise;
          add('first');
        },
        async ({ add }) => {
          add('second');
          first.resolve();
        },
        async () => {
          throw new Error('broken');
        },
        async ({ add }) => {
          add('fourth');
        },
      ])
    )
    .source({ wakes: source(wakes()) })
    .on(
      (sources) => sources.wakes,
      async (request, { wake }) => {
        await wake(request);
      }
    )
    .on(
      (sources) => sources.hooks.failed,
      async (failure) => {
        failures.push(failure);
      }
    )
    .run(
      simple({
        systemPrompt: 'charter',
        load: async () => {
          throw new Error('no script is run');
        },
        signatures: async () => '',
        script: { file: import.meta.path, name: 'Script' },
      })
    );

  expect(prompts).toHaveLength(1);
  expect(prompts[0]?.endsWith('charter\n\nfirst\n\nsecond\n\nfourth')).toBe(
    true
  );
  expect(JSON.stringify(failures)).toContain('broken');
});
