/**
 * A scenario: given this event, the agent does X. It runs one wake on the
 * eval's world (`eval/`) with a scripted brain instead of a model, so it is
 * deterministic and free, and hands back what the wake left behind (posts,
 * mail, files, commits) for the test to assert.
 *
 * The world's stand-ins (`eval/world/*`) mirror the real capabilities, so a
 * scenario's script calls the same functions the agent does. Start from a
 * fixture of the eval set (`fixtures` by id) or build one with `eval/fixtures/common.ts`.
 */
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Agent } from '@macro-inc/muppet/core/agent';
import type { CodeMode } from '@macro-inc/muppet/core/code';
import type { Arm } from '../eval/arms.ts';
import type { Fixture } from '../eval/fixture.ts';
import { fixtures } from '../eval/fixtures/index.ts';
import { type RunResult, runOnce } from '../eval/run.ts';

const here = import.meta.dir;
/** The world's capabilities a script imports, by area. */
const worldFiles = {
  script: join(here, '..', 'eval', 'world', 'script.ts'),
  chat: join(here, '..', 'eval', 'world', 'chat.ts'),
  mailbox: join(here, '..', 'eval', 'world', 'mailbox.ts'),
  self: join(here, '..', 'eval', 'world', 'self.ts'),
  about: join(here, '..', 'eval', 'world', 'about.ts'),
} as const;

const worldAreas = ['chat', 'mailbox', 'self', 'about'] as const;
export type WorldArea = (typeof worldAreas)[number];

/**
 * A code-mode script that imports functions from the world's areas and runs
 * `body` as `main`, with `context` in scope:
 * `worldScript({ chat: ['postMessage'] }, "return postMessage(context, {...});")`.
 */
export const worldScript = (
  imports: Readonly<Partial<Record<WorldArea, readonly string[]>>>,
  body: string
): string =>
  [
    `import type { Script } from ${JSON.stringify(worldFiles.script)};`,
    ...worldAreas.flatMap((area) => {
      const names = imports[area];
      return names === undefined
        ? []
        : [
            `import { ${names.join(', ')} } from ${JSON.stringify(worldFiles[area])};`,
          ];
    }),
    'export async function main({ context }: Script) {',
    body,
    '}',
  ].join('\n');

/** An eval fixture by id; throws if there is none, so a renamed fixture fails loudly. */
export const fixtureById = (id: string): Fixture => {
  const found = fixtures.find((fixture) => fixture.id === id);
  if (found === undefined) throw new Error(`no eval fixture ${id}`);
  return found;
};

export type Act = (wake: {
  /** The request the package's own handler built for this event. */
  readonly request: string;
  readonly systemPrompt: string;
  /** Runs a script as the agent would, through code mode. */
  readonly execute: CodeMode['execute'];
}) => Promise<string>;

/**
 * Wakes the agent once on `fixture`'s event, where its brain is `act`: what a
 * good brain would do, written out. Returns the run: `effects`, `reply`,
 * `checks` (the fixture's own) and `escapes`.
 */
export const runScenario = async (
  fixture: Fixture,
  act: Act
): Promise<RunResult> => {
  const out = await mkdtemp(join(tmpdir(), 'scenario-'));
  const brain: Agent = {
    wake: async ({ request, systemPrompt, state }) => ({
      kind: 'done',
      reply: await act({ request, systemPrompt, execute: state.code.execute }),
    }),
  };
  const arm: Arm = {
    name: 'A',
    brain: 'pi',
    model: 'scripted',
    build: () => ({ agent: brain }),
  };
  try {
    return await runOnce(fixture, arm, 1, {
      out,
      chromium: '',
      scriptTimeoutMs: 30_000,
      // The scripted brain calls no model.
      models: () =>
        Promise.reject(new Error('a scenario has no model runtime')),
    });
  } finally {
    await rm(out, { recursive: true, force: true });
  }
};
