import { expect, test } from 'bun:test';
import { memoryStore, scheduler } from '@macro-inc/muppet/utilities/schedules';
import { invoke } from '../../../../test/invoke.ts';
import { fakeContext } from '../../../../testing/index.ts';
import packageRoles from '../../../agent/roles.json' with { type: 'json' };
import { Roles } from '../../../agent/roles.ts';
import { passthrough } from '../../../agent/trace.ts';
import { tick } from '../../heartbeat/schedules.ts';
import { mcpContext } from '../../mcp/context.ts';
import { screenPorts } from '../../screen/context.ts';
import { secretsContext } from '../../secrets/context.ts';
import { aboutPorts, libraryPorts } from '../context.ts';
import { aboutModule } from '../index.ts';
import { type AboutFacts, type AboutPorts, picture } from '../picture.ts';

const facts: AboutFacts = {
  me: 'macro|ada@agents.example',
  name: 'Ada',
  owner: 'macro|olive@example.com',
  root: '/home/macro/agent/workspace',
  roles: Roles.parse(packageRoles),
  budget: { perRunUsd: 5, perDayUsd: 50 },
};

/** Every part answering, as on a teammate with everything set up. */
const everything: AboutPorts = {
  ownerName: async () => 'Olive',
  teamName: async () => 'Launch',
  identityWritten: async () => true,
  browserReady: async () => true,
  screen: async () => ({ kind: 'you' }),
  mailbox: async () => ({ address: 'ada@mail.example', notice: undefined }),
  tasks: async () => [{ label: 'Write the launch notes', status: 'running' }],
  schedules: async () => [
    { name: 'weekly-digest', next: '2026-12-07T09:00:00Z' },
  ],
  apps: async () => [{ name: 'Linear', kind: 'app' }],
  vault: async () => ({ kind: 'open' }),
  spentToday: async () => 1.234,
  pausedForCredits: async () => false,
  skills: async () => ['sign-up', 'log-in', 'write-brain-tests'],
  ownCapabilities: async () => [
    { name: 'weather', tested: true },
    { name: 'habits', tested: false },
  ],
  voice: async () => 'aura-2-orion-en',
};

test('a teammate with everything set up is told all of it, from its live state', async () => {
  expect(await picture(everything, facts)).toEqual({
    you: {
      id: 'macro|ada@agents.example',
      name: 'Ada',
      identityWritten: true,
      voice: 'aura-2-orion-en',
    },
    owner: { id: 'macro|olive@example.com', name: 'Olive' },
    team: { name: 'Launch' },
    computer: { browser: 'ready', files: '/home/macro/agent/workspace' },
    email: { address: 'ada@mail.example' },
    macro: [
      'documents',
      'channels and DMs',
      'tasks',
      'calendar',
      'databases',
      'search across Macro',
    ],
    tasks: [{ label: 'Write the launch notes', status: 'running' }],
    schedules: [{ name: 'weekly-digest', next: '2026-12-07T09:00:00Z' }],
    connectedApps: [{ name: 'Linear', kind: 'app' }],
    passwords:
      "your team's vault: search it, and use logins and API keys you have access to (ask your owner with requestSecretAccess for others)",
    models: {
      brain: 'openai/gpt-6.2-sol',
      quick: 'google/gemini-4-hydrogen',
      vision: 'anthropic/claude-haiku-4-5-20251001',
      deep: 'openai/gpt-6.2-sol',
      decide: 'macro/jev',
      call: 'openai/gpt-6.2-sol',
      listen: 'google/gemini-4-hydrogen',
    },
    budget: {
      perRunUsd: 5,
      perDayUsd: 50,
      spentTodayUsd: 1.23,
      pausedForCredits: false,
      whenOutOfCredits:
        'When your owner is out of AI credits your runs stop: your owner is told once, people who message you get a short line, and you carry on by yourself once credits are back.',
    },
    skills: ['sign-up', 'log-in', 'write-brain-tests'],
    yourCapabilities: [
      { name: 'weather', tested: true },
      { name: 'habits', tested: false },
    ],
    yourLibraries:
      'When a bug in a library you run on (@macro-inc/teammate, @macro-inc/muppet or another installed package) blocks you, patch it: patchLibrary, then recordPatch, then land the branch (the patch-library skill has the steps). A patch takes effect at your next restart, and one that no longer applies after an update is left off and shown to you. Never package.json or build config.',
    yoursToChange:
      "Your computer and your brain are yours. When something is in your way, change it: fork or patch a library (yourLibraries), write a capability or skill, install and configure any program, other coding agents included (the home-manager skill keeps it declared and reversible), change your settings, face, name, role and voice, run experiments, build something new. Keep it reversible: a branch, commits, a Home Manager generation. The only hard lines: what is your owner's to approve waits for their yes (askYourOwner), and secrets follow the vault rules.",
    askYourOwner:
      'DM your owner (dmOwner) before an action "When you need your owner" lists, unless they asked for it, and for what only they have (a phone number, card or ID check, their own accounts); decide everything else yourself.',
    unavailable: [],
  });
});

test('about schedules show only non-internal entries, regardless of name', async () => {
  const base = fakeContext();
  const schedules = scheduler({
    store: memoryStore(),
    clock: base.clock,
    tz: base.config.timeZone,
  });
  await schedules.set('private-check', { every: '1h', internal: true });
  await schedules.set(tick, { every: '2h' });
  await schedules.set('public-check', { every: '3h', internal: false });
  const ports = aboutPorts(
    base,
    {
      mailbox: { info: async () => ({ address: '', notice: undefined }) },
      jobs: { list: async () => ({ digests: [], invalid: [] }) },
      schedules,
      mcp: mcpContext(base).decorations.mcp,
      secrets: secretsContext(base, schedules).decorations.secrets,
      screen: screenPorts(base),
      skills: { list: async () => [], guides: () => [] },
      credits: { read: async () => undefined },
      own: [],
    },
    libraryPorts(base, [])
  );
  expect((await ports.schedules()).map(({ name }) => name).sort()).toEqual([
    'public-check',
    tick,
  ]);
});

test('what is not there is left out and said to be unavailable, with why, never guessed', async () => {
  const about = await picture(
    {
      ...everything,
      browserReady: async () => {
        throw new Error('no desktop on this computer');
      },
      mailbox: async () => {
        throw new Error(
          'the mailbox service is down at https://email.internal/agent-mailbox?key=sk_0123456789abcdef0123456789abcdef'
        );
      },
      apps: () => new Promise(() => undefined),
      vault: async () => ({
        kind: 'closed',
        why: "secrets aren't turned on for this team",
      }),
    },
    facts,
    50
  );
  expect(about.computer).toEqual({ files: '/home/macro/agent/workspace' });
  expect(about.email).toBeUndefined();
  expect(about.connectedApps).toBeUndefined();
  expect(about.passwords).toBeUndefined();
  expect(about.unavailable).toEqual([
    { part: 'browser', why: 'no desktop on this computer' },
    { part: 'email', why: 'the mailbox service is down at <address>' },
    { part: 'connected apps', why: "didn't answer in time" },
    { part: 'passwords', why: "secrets aren't turned on for this team" },
  ]);
});

test('a screen someone took over says so, and a stand-in mailbox says it is not live', async () => {
  const about = await picture(
    {
      ...everything,
      screen: async () => ({ kind: 'person', name: 'Olive' }),
      mailbox: async () => ({
        address: 'ada@fake-vendor.invalid',
        notice: 'fake vendor, not live',
      }),
    },
    facts
  );
  expect(about.computer?.screen).toBe(
    'taken over by Olive: hands off until it is handed back'
  );
  expect(about.email).toEqual({
    address: 'ada@fake-vendor.invalid',
    notice: 'fake vendor, not live',
  });
});

test('aboutMe takes nothing but the context', async () => {
  const context = {
    about: everything,
    trace: passthrough,
    config: {
      me: facts.me,
      owner: facts.owner,
      root: facts.root,
      roles: facts.roles,
      budget: facts.budget,
      identity: { name: 'Ada', email: 'ada@agents.example' },
    },
  };
  const answered = await invoke(aboutModule, 'aboutMe', context);
  expect(answered.kind).toBe('succeeded');
  expect(
    (await invoke(aboutModule, 'aboutMe', context, { secret: true })).kind
  ).toBe('invalid');
});
