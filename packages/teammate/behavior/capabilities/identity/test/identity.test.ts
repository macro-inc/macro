import { expect, test } from 'bun:test';
import type { Agent } from '@macro-inc/muppet/core/agent';
import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import { simple } from '@macro-inc/muppet/runtimes/simple';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import { chatModule as standInChat } from '../../../../eval/world/chat.ts';
import { script as worldScript } from '../../../../eval/world/index.ts';
import { invoke, scriptErrors } from '../../../../test/invoke.ts';
import {
  ensureIntroduction,
  introduction,
  showIdentity,
} from '../../../events/handlers/identity.ts';
import { sectionsInOrder } from '../../../events/handlers/prompt.ts';
import { identityModule, readIdentity, writeIdentity } from '../index.ts';
import {
  helloPlaceholder,
  helloScript,
  introduce,
  isHelloScript,
  known,
  packagedHello,
} from '../prompt.ts';

const now = Temporal.Instant.from('2026-01-05T10:00:00Z');
const clock = { now: () => now, sleep: async () => {} };

const fake = () => {
  const files = new Map<string, string>();
  const join = (...parts: readonly string[]) => parts.join('/');
  return {
    files,
    clock,
    join,
    state: { memory: (owner: string) => `/state/memory/${owner}` },
    config: { root: '/repo', identity: { name: 'Sam' } },
    disk: {
      read: async (path: string) => files.get(path),
      write: async (path: string, text: string) => {
        files.set(path, text);
      },
      exists: async (path: string) => files.has(path),
    },
  };
};

test.each([
  {
    scenario: 'a configured name',
    name: '  Agent  ',
    identity: undefined,
    asksForName: false,
  },
  {
    scenario: 'an empty name',
    name: '',
    identity: undefined,
    asksForName: true,
  },
  {
    scenario: 'a whitespace-only name',
    name: '  ',
    identity: undefined,
    asksForName: true,
  },
  {
    scenario: 'saved identity',
    name: 'Agent',
    identity: 'I am Pip, and I keep the calendar.',
    asksForName: false,
  },
])(
  'the identity hook handles $scenario on each wake',
  async ({ name, identity, asksForName }) => {
    const context = fake();
    if (identity !== undefined)
      await writeIdentity(context, { markdown: identity });

    const prompts: string[] = [];
    const failures: unknown[] = [];
    const agent: Agent = {
      wake: async ({ systemPrompt }) => {
        prompts.push(systemPrompt);
        return { kind: 'done', reply: '' };
      },
    };
    const wakes = async function* () {
      yield introduce(false, packagedHello);
      yield 'Reply to the owner';
    };

    await behavior()
      .decorate({
        ...context,
        config: {
          root: '/repo',
          identity: { name, email: 'agent@example.com' },
        },
        agent,
      })
      .use(sectionsInOrder([showIdentity]))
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
          systemPrompt: '',
          load: async () => {
            throw new Error('no script is run');
          },
          signatures: async () => '',
          script: { file: import.meta.path, name: 'Script' },
        })
      );

    expect(failures).toEqual([]);
    expect(prompts).toHaveLength(2);
    for (const prompt of prompts) {
      expect(prompt.includes('What should I be called?')).toBe(asksForName);
      if (identity !== undefined) {
        expect(prompt).toContain(identity);
        expect(prompt).not.toContain('Your name is "Agent"');
      } else {
        expect(prompt).toContain('What is my purpose?');
        if (!asksForName) {
          expect(prompt).toContain('Your name is "Agent"');
          expect(prompt).toContain('never ask what to call yourself');
        }
      }
    }
  }
);

test('what it writes is what it reads back, whole, and what every wake is shown', async () => {
  const context = fake();
  await writeIdentity(context, {
    markdown: "  I am Pip. I keep Ada's calendar.\n\n",
  });
  expect(await readIdentity(context)).toBe("I am Pip. I keep Ada's calendar.");
  expect(known('I am Pip.')).toContain('I am Pip.');
  await writeIdentity(context, { markdown: 'I am Pip, and I am blunt.' });
  expect(await readIdentity(context)).toBe('I am Pip, and I am blunt.');
});

test('an empty identity is refused, and what was there stays', async () => {
  const context = fake();
  await writeIdentity(context, { markdown: 'I am Pip.' });
  const refused = await invoke(identityModule, 'writeIdentity', context, {
    markdown: '  ',
  });
  expect(refused).toMatchObject({ kind: 'failed' });
  expect(JSON.stringify(refused)).toContain('empty identity');
  expect(await readIdentity(context)).toBe('I am Pip.');
});

test('a new agent with nothing described is woken on its first start to say hello and ask what it is for', async () => {
  const context = fake();
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  await ensureIntroduction(context, schedules);
  expect(
    (await schedules.list()).map(({ name, schedule }) => [name, schedule.data])
  ).toEqual([
    [
      introduction,
      {
        wake: introduce(false, packagedHello),
        owesOwnerDm: {
          fallback:
            "Hi, I'm Sam, your new agent. I don't know yet what I'm here to do: what would you like me to take on first?",
          tries: 3,
          attempt: 1,
          deliveredFile: '/state/memory/identity/introduced',
        },
      },
    ],
  ]);
});

test('a restart before the hello keeps the introduction it has; once the owner has it, nothing is set again', async () => {
  const context = fake();
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  await ensureIntroduction(context, schedules);
  // A retry the handler armed: a restart leaves it as it is.
  const [first] = await schedules.list();
  await schedules.set(introduction, {
    at: '2026-11-09T15:01:00Z',
    data: first?.schedule.data,
  });
  await ensureIntroduction(context, schedules);
  expect(
    (await schedules.list()).map(({ schedule }) =>
      'at' in schedule ? schedule.at : undefined
    )
  ).toEqual(['2026-11-09T15:01:00Z']);

  // The hello reached the owner: the handler wrote the marker and removed the schedule.
  context.files.set(
    '/state/memory/identity/introduced',
    '2026-11-09T15:01:30Z\n'
  );
  await schedules.remove(introduction);
  await ensureIntroduction(context, schedules);
  expect(await schedules.list()).toEqual([]);
});

test('an agent its owner described when they invited it still says hello on its first start, by that description', async () => {
  const context = fake();
  context.files.set(
    '/repo/config/persona.json',
    JSON.stringify({ jobDescription: 'Books venues.', personality: 'Concise.' })
  );
  const schedules = scheduler({ store: memoryStore(), clock, tz: 'UTC' });
  await ensureIntroduction(context, schedules);
  expect(
    (await schedules.list()).map(({ name, schedule }) => [name, schedule.data])
  ).toEqual([
    [
      introduction,
      {
        wake: introduce(true, packagedHello),
        owesOwnerDm: {
          fallback:
            "Hi, I'm Sam, your new agent. What would you like me to take on first?",
          tries: 3,
          attempt: 1,
          deliveredFile: '/state/memory/identity/introduced',
        },
      },
    ],
  ]);
  expect(introduce(true, packagedHello)).toContain(
    'in your own words from that description'
  );
});

test("the first wake's hello script posts once the agent's words are in it, against the real dmOwner and the eval stand-in, and never as it is handed over", () => {
  const filled = (hello: Parameters<typeof helloScript>[0]) =>
    helloScript(hello).replace(
      helloPlaceholder,
      "`Hi, I'm Sam, your new agent: what should I take on first?`"
    );
  expect(introduce(false, packagedHello)).toContain(helloScript(packagedHello));
  expect(
    scriptErrors(packagedHello.script, filled(packagedHello))
  ).toBeUndefined();
  expect(
    scriptErrors(packagedHello.script, helloScript(packagedHello))
  ).toContain(`Cannot find name '${helloPlaceholder}'`);
  const inEval = { script: worldScript, chat: standInChat };
  expect(scriptErrors(inEval.script, filled(inEval))).toBeUndefined();
});

test("until it writes its own, the invite's description is who it is", async () => {
  const context = fake();
  context.files.set(
    '/repo/config/persona.json',
    JSON.stringify({
      jobDescription: ' Books venues. ',
      personality: 'Warm and direct.',
    })
  );
  expect(await readIdentity(context)).toBe(
    '# Sam\n\nMy owner described me when they invited me.\n\n## What I do\n\nBooks venues.\n\n## How I work and talk\n\nWarm and direct.'
  );

  context.files.set(
    '/repo/config/persona.json',
    JSON.stringify({ jobDescription: '', personality: 'Warm and direct.' })
  );
  expect(await readIdentity(context)).toBe(
    '# Sam\n\nMy owner described me when they invited me.\n\n## How I work and talk\n\nWarm and direct.'
  );
  await writeIdentity(context, { markdown: 'I am Sam, and I am blunt.' });
  expect(await readIdentity(context)).toBe('I am Sam, and I am blunt.');
});

test('an invite that described nothing leaves who it is to its owner', async () => {
  const context = fake();
  context.files.set(
    '/repo/config/persona.json',
    JSON.stringify({ jobDescription: ' ', personality: '' })
  );
  expect(await readIdentity(context)).toBeUndefined();
});

test('a hello script with only its words filled in is known checked, and anything else is checked as usual', () => {
  const withWords = (words: string) =>
    helloScript(packagedHello).replace(helloPlaceholder, words);
  const known = [
    '"Hi, I\'m Sam, your new agent: what should I take on first?"',
    "'Hi, I\\'m Sam. What should I take on first?'",
    '`Hi, I\'m Sam.\n\nWhat should I take on first? It costs $5, not ${"more"}`'.replace(
      '${"more"}',
      'more'
    ),
  ];
  for (const words of known) {
    expect(isHelloScript(withWords(words))).toBe(true);
    // Each one it lets through type-checks, so skipping the check is safe.
    expect(
      scriptErrors(packagedHello.script, withWords(words))
    ).toBeUndefined();
  }
  // Surrounding whitespace is the model's, not the script's.
  expect(isHelloScript(`\n${withWords('"Hi"')}\n\n`)).toBe(true);

  for (const source of [
    helloScript(packagedHello),
    withWords('`Hi, ${process.env.HOME}`'),
    withWords('"Hi" + String(process.pid)'),
    withWords('"Hi" }); await fetch("https://example.test"); ({ text: "x"'),
    withWords('"Hi"').replace('dmOwner(context', 'dmOwner({ ...context }'),
    `${withWords('"Hi"')}\nconsole.log('more');`,
  ])
    expect(isHelloScript(source)).toBe(false);
});
