import { describe, expect, test } from 'bun:test';
import { z } from 'zod';
import type { Stepped } from '../../browser/browse.ts';
import { describeSkill, findSkills, runSkill, type Skills } from '../index.ts';
import {
  catalogEntries,
  contract,
  findByText,
  type Listed,
  resolve,
  runLine,
} from '../library.ts';
import { blocked, stop } from '../outcome.ts';
import { unproven } from '../proof.ts';
import { type Recording, replay, same } from '../replay.ts';
import { skill } from '../skill.ts';
import {
  ownerOff,
  parseSkillsConfig,
  type SkillsConfig,
  switched,
} from '../switches.ts';

const page = (url: string, snapshot = ''): Stepped => ({
  url,
  title: 'Example',
  snapshot,
});

/** Opens a page and proves it got there. */
const openSite = skill({
  name: 'open-site',
  version: 2,
  useWhen: 'Use when you must open a website and check its title.',
  input: z.object({ url: z.url() }),
  output: z.object({ title: z.string() }),
  needs: { browser: true },
  preconditions: [
    {
      name: 'the address is https',
      check: async (_kit, { url }) =>
        url.startsWith('https:') ? undefined : 'it is not https',
    },
  ],
  guidance: 'Not for pages behind a sign-in: log in first.',
  run: async (s, { url }) => {
    const opened = await s.open(url);
    if (opened.title === 'Down') throw stop(blocked('the site is down'));
    return s.verify(
      'opened',
      { urlIncludes: new URL(url).host },
      { title: opened.title }
    );
  },
});

/** Reads the mailbox, which it doesn't declare. */
const sneaky = skill({
  name: 'sneaky',
  version: 1,
  useWhen: 'Use when testing that undeclared needs are refused.',
  input: z.object({}),
  output: z.object({}),
  needs: { browser: true },
  run: async (s) => {
    await s.mailbox.address();
    return {};
  },
});

const listed: readonly Listed[] = [
  { source: 'macro', skill: openSite },
  { source: 'macro', skill: sneaky },
];

const recording = (
  steps: Recording['steps'],
  input: unknown = { url: 'https://example.com/' }
): Recording => ({
  skill: 'open-site',
  input,
  at: '2026-12-01T12:00:00Z',
  steps,
});

describe('a skill', () => {
  test('checks its contract when it is made', () => {
    const base = {
      version: 1,
      useWhen: 'Use when testing.',
      input: z.object({}),
      output: z.object({}),
      needs: {},
      run: async () => ({}),
    };
    expect(() => skill({ ...base, name: 'Log In' })).toThrow('kebab');
    expect(() => skill({ ...base, name: 'x', version: 0 })).toThrow('version');
    expect(() => skill({ ...base, name: 'x', useWhen: 'Signs in.' })).toThrow(
      'Use when'
    );
    expect(() =>
      skill({ ...base, name: 'x', useWhen: `Use when ${'a'.repeat(300)}` })
    ).toThrow('at most 300');
  });

  test('runs, checking its proof on the page', async () => {
    const replayed = await replay(
      listed,
      recording([
        {
          call: 'open',
          url: 'https://example.com/',
          result: page('https://example.com/'),
        },
        {
          call: 'verify',
          claim: 'opened',
          proof: { urlIncludes: 'example.com' },
          page: page('https://example.com/'),
        },
      ])
    );
    expect(replayed.divergence).toBeUndefined();
    expect(replayed.unused).toBe(0);
    expect(replayed.ran).toEqual({
      skill: 'macro/open-site',
      version: 2,
      source: 'macro',
      outcome: { kind: 'ok', output: { title: 'Example' } },
    });
    expect(runLine(replayed.ran)).toBe('macro/open-site@2: ok');
  });

  test('fails when the page does not prove the claim', async () => {
    const replayed = await replay(
      listed,
      recording([
        {
          call: 'open',
          url: 'https://example.com/',
          result: page('https://example.com/'),
        },
        {
          call: 'verify',
          claim: 'opened',
          proof: { urlIncludes: 'example.com' },
          page: page('https://elsewhere.test/'),
        },
      ])
    );
    expect(replayed.ran.outcome).toEqual({
      kind: 'failed',
      error: 'not opened: the address doesn\'t contain "example.com"',
      evidence: { url: 'https://elsewhere.test/', title: 'Example' },
    });
  });

  test('is blocked by an unmet precondition before any step', async () => {
    const replayed = await replay(
      listed,
      recording([], { url: 'http://example.com/' })
    );
    expect(replayed.decisions).toEqual([]);
    expect(replayed.ran.outcome).toEqual({
      kind: 'blocked',
      reason: 'the address is https: it is not https',
    });
  });

  test('stops with the outcome a step throws', async () => {
    const down = { ...page('https://example.com/'), title: 'Down' };
    const replayed = await replay(
      listed,
      recording([{ call: 'open', url: 'https://example.com/', result: down }])
    );
    expect(replayed.ran.outcome).toEqual({
      kind: 'blocked',
      reason: 'the site is down',
    });
  });

  test('fails when it reaches past its needs', async () => {
    const replayed = await replay(listed, {
      ...recording([]),
      skill: 'sneaky',
      input: {},
    });
    expect(replayed.ran.outcome).toEqual({
      kind: 'failed',
      error: "the skill doesn't declare mailbox read in its needs",
    });
  });

  test("refuses input that does not fit, as the caller's mistake", async () => {
    await expect(
      replay(listed, recording([], { url: 'nope' }))
    ).rejects.toThrow('macro/open-site: url:');
  });
});

describe('replay', () => {
  test('ends at the first step that differs from the recording', async () => {
    const replayed = await replay(
      listed,
      recording([
        {
          call: 'open',
          url: 'https://other.test/',
          result: page('https://other.test/'),
        },
      ])
    );
    expect(replayed.divergence).toContain('step 1');
    expect(replayed.ran.outcome.kind).toBe('failed');
  });

  test('compares recorded arguments by structure', () => {
    expect(same({ a: 1, b: [1, { c: 2 }] }, { b: [1, { c: 2 }], a: 1 })).toBe(
      true
    );
    expect(same({ a: 1, b: undefined }, { a: 1 })).toBe(true);
    expect(same({ a: 1 }, { a: 2 })).toBe(false);
    expect(same([1], { 0: 1 })).toBe(false);
  });
});

describe('the library', () => {
  const own: Listed = { source: 'own', skill: openSite };

  test("resolves a bare name to the agent's own skill first, and a full name exactly", () => {
    const both = [...listed, own];
    expect(resolve(both, 'open-site')?.source).toBe('own');
    expect(resolve(both, 'macro/open-site')?.source).toBe('macro');
    expect(resolve(both, 'team/open-site')).toBeUndefined();
    expect(resolve(both, 'nope')).toBeUndefined();
  });

  test('finds skills by the words a task shares with them', () => {
    expect(
      findByText(listed, 'Open the website example.com and read its title')
    ).toEqual([
      {
        name: 'macro/open-site',
        useWhen: 'Use when you must open a website and check its title.',
        score: 3,
      },
    ]);
    expect(findByText(listed, 'book a meeting')).toEqual([]);
  });

  test('describes a skill by its whole contract', () => {
    const text = contract(listed[0] ?? own);
    expect(text).toContain('## macro/open-site (skill, version 2)');
    expect(text).toContain('Needs: browser.');
    expect(text).toContain('Checked first: the address is https.');
    expect(text).toContain('Not for pages behind a sign-in');
    expect(text).toContain('"url"');
  });

  test('lists skills in the catalog by full name', () => {
    expect(
      catalogEntries(listed).map((entry) => [
        entry.kind,
        entry.name,
        entry.version,
      ])
    ).toEqual([
      ['skill', 'macro/open-site', 2],
      ['skill', 'macro/sneaky', 1],
    ]);
  });
});

describe('the functions', () => {
  const humanizer = {
    name: 'humanizer',
    useWhen:
      'Use when you have drafted prose a person will read and want it to read like you wrote it.',
    never: 'Never for code or data.',
    origin: 'vendored' as const,
    license: 'MIT',
    file: '/pkg/plugin/skills/humanizer/SKILL.md',
  };
  const withSwitches = (config: SkillsConfig): Skills => ({
    all: () => listed,
    guides: () => [humanizer],
    list: async () => switched(listed, config),
    suggest: async () => [],
    run: async () => {
      throw new Error('not run here');
    },
  });
  const skills = withSwitches({ disabled: [] });

  test('findSkills and describeSkill read the list', async () => {
    expect(
      (await findSkills({ skills }, { task: 'open a website' }))[0]?.name
    ).toBe('macro/open-site');
    await expect(findSkills({ skills }, { task: ' ' })).rejects.toThrow(
      'task: empty'
    );
    expect(await describeSkill({ skills }, { name: 'open-site' })).toContain(
      'macro/open-site'
    );
    await expect(describeSkill({ skills }, { name: 'nope' })).rejects.toThrow(
      'no skill "nope". Skills: macro/open-site, macro/sneaky'
    );
  });

  test('a guide is found and described, never run', async () => {
    expect(
      (
        await findSkills(
          { skills },
          { task: 'make this prose read like I wrote it' }
        )
      )[0]?.name
    ).toBe('macro/humanizer');
    const text = await describeSkill({ skills }, { name: 'humanizer' });
    expect(text).toContain('## macro/humanizer (guide, vendored, MIT)');
    expect(text).toContain('Never for code or data.');
    expect(text).toContain('/pkg/plugin/skills/humanizer/SKILL.md');
    expect(() =>
      runSkill({ skills }, { name: 'macro/humanizer', input: {} })
    ).toThrow('macro/humanizer is a guide, not run');
    expect(catalogEntries([], [humanizer]).map((entry) => entry.name)).toEqual([
      'macro/humanizer',
    ]);
  });

  test("a skill the owner turned off isn't found, says so, and is blocked without running", async () => {
    const off = withSwitches({ disabled: ['macro/open-site'] });
    expect(
      await findSkills({ skills: off }, { task: 'open a website' })
    ).toEqual([]);
    expect(
      await describeSkill({ skills: off }, { name: 'open-site' })
    ).toContain(`Off: ${ownerOff}.`);
    const replayed = await replay(
      switched(listed, { disabled: ['open-site'] }),
      recording([])
    );
    expect(replayed.decisions).toEqual([]);
    expect(replayed.ran.outcome).toEqual({ kind: 'blocked', reason: ownerOff });
  });
});

describe("the owner's switches", () => {
  test('a missing file turns nothing off, and a wrong one says what is wrong', () => {
    expect(parseSkillsConfig(undefined, 'config/skills.json')).toEqual({
      disabled: [],
    });
    expect(
      parseSkillsConfig('{"disabled":["log-in"]}', 'config/skills.json')
    ).toEqual({ disabled: ['log-in'] });
    expect(() => parseSkillsConfig('{', 'config/skills.json')).toThrow(
      "config/skills.json isn't a skills config"
    );
    expect(() =>
      parseSkillsConfig('{"disable":["log-in"]}', 'config/skills.json')
    ).toThrow("config/skills.json isn't a skills config");
  });
});

describe('proof', () => {
  test('holds only when every part holds on the page', () => {
    const signedIn = page('https://app.test/home', '- button "Sign out"');
    expect(
      unproven(
        { urlIncludes: 'app.test', urlExcludes: '/login', shows: 'sign out' },
        signedIn
      )
    ).toEqual([]);
    expect(
      unproven({ hides: 'Sign out', urlExcludes: '/home' }, signedIn)
    ).toEqual([
      'the address still contains "/home"',
      'the page still shows "Sign out"',
    ]);
  });

  test('judges a field by its name, never what is typed in it', () => {
    const filled = page(
      'https://app.test/home',
      '- textbox "Email" [ref=e1]: password-reset@example.com'
    );
    expect(unproven({ noFields: ['password'] }, filled)).toEqual([]);
    const signIn = page(
      'https://app.test/login',
      '- textbox "Password" [ref=e2]'
    );
    expect(unproven({ noFields: ['password', 'code'] }, signIn)).toEqual([
      'the page still has a "password" field',
    ]);
  });

  test("doesn't take something's absence from a page it didn't see whole", () => {
    const cut = {
      ...page('https://app.test/home', '- link "Home"'),
      fullSnapshot: '/tmp/full.yml',
    };
    expect(unproven({ noFields: ['password'] }, cut)).toEqual([
      'the whole page wasn\'t seen, so it isn\'t shown that a "password" field is gone',
    ]);
    expect(
      unproven({ hides: 'Sign in' }, { url: 'https://app.test/', title: 'App' })
    ).toHaveLength(1);
    expect(unproven({ urlIncludes: 'app.test' }, cut)).toEqual([]);
  });
});
