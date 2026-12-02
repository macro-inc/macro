/**
 * The fast loop on a real Chromium over local fixture pages, with the
 * decision and text models replaced by a scripted policy: what is checked
 * is the browser side (one observation, refs, secrets, execution on the
 * observed node, the next observation), not the models.
 * Runs when `chromium` is on PATH (the agent's image has it), like `chromium.test.ts`.
 */
import { afterAll, beforeAll, expect, test } from 'bun:test';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { chromium, type Running } from '@macro-inc/muppet/utilities/browser';
import { passthrough } from '../../../agent/trace.ts';
import { type Step, type Stepped, step } from '../browse.ts';
import type { DecisionInput } from '../fast/decision.ts';
import { type Answers, runSubgoal } from '../fast/loop.ts';
import { browserSession } from '../session.ts';

const executable = Bun.which('chromium');
const port = 9447;

let profile = '';
let running: Running | undefined;
let site: ReturnType<typeof Bun.serve> | undefined;
let session: ReturnType<typeof browserSession> | undefined;
let saved = '';

const pages: Readonly<Record<string, string>> = {
  '/form': `<h1>Profile</h1><form onsubmit="event.preventDefault(); fetch('/save', { method: 'POST', body: name.value + '|' + country.value }).then(() => { document.body.innerHTML = '<p>Saved</p>' })">
    <label>Name <input id="name"></label>
    <label>Country <select id="country"><option value="fr">France</option><option value="no">Norway</option></select></label>
    <button>Save</button></form>
    <div style="height: 3000px"></div><button>Far below</button>`,
  '/search': `<h1>Search</h1><input aria-label="Search" onkeydown="if (event.key === 'Enter') document.body.innerHTML = '<p>Results for ' + this.value + '</p>'">`,
  '/login': `<h1>Sign in</h1><label>Email <input id="email" autocomplete="username"></label>
    <label>Password <input id="password" type="password"></label><button>Sign in</button>`,
};

beforeAll(async () => {
  if (executable === null) return;
  profile = await mkdtemp(join(tmpdir(), 'agent-fast-'));
  running = await chromium({ profile, port, executable });
  site = Bun.serve({
    port: 0,
    hostname: '127.0.0.1',
    fetch: async (request) => {
      const { pathname } = new URL(request.url);
      if (pathname === '/save') {
        saved = await request.text();
        return new Response('ok');
      }
      const body = pages[pathname];
      return body === undefined
        ? new Response('no', { status: 404 })
        : new Response(`<!doctype html><title>Fixture</title>${body}`, {
            headers: { 'content-type': 'text/html' },
          });
    },
  });
  session = browserSession({
    endpoint: `http://127.0.0.1:${port}`,
    downloads: join(profile, 'downloads'),
    snapshots: join(profile, 'snapshots'),
    join,
  });
});

afterAll(async () => {
  await session?.close();
  site?.stop(true);
  await running?.stop();
  if (profile !== '') await rm(profile, { recursive: true, force: true });
});

const at = (path: string) => `http://127.0.0.1:${site?.port}${path}`;

const run = (action: Step): Promise<Stepped> => {
  if (session === undefined) throw new Error('no session');
  return step(
    {
      driver: async () => ({ kind: 'agent' }),
      session: session.step,
      trace: passthrough,
    },
    action
  );
};

/** The ref of the control line that starts with `prefix`, e.g. `textbox "Name"`. */
const refOf = (input: DecisionInput, prefix: string): string | undefined =>
  /^\[([^\]]+)\] (.*)$/
    .exec(input.controls.find((line) => line.includes(`] ${prefix}`)) ?? '')
    ?.at(1);

/** Like Jev: every question gets an answer, 0 unless the policy gives one. */
const everyAnswered = (
  questions: Readonly<Record<string, string>>,
  answers: Answers
): Answers => ({
  probabilities: {
    ...Object.fromEntries(Object.keys(questions).map((key) => [key, 0])),
    ...answers.probabilities,
  },
  unanswered: [],
});

/** Fill the name, pick Norway, save, then DONE: what a good decision model would do here. */
const formPolicy = (input: DecisionInput): Answers => {
  const name = refOf(input, 'textbox "Name"');
  const country = refOf(input, 'combobox "Country"');
  const save = refOf(input, 'button "Save"');
  const nameLine =
    input.controls.find((line) => line.includes('textbox "Name"')) ?? '';
  const countryLine =
    input.controls.find((line) => line.includes('combobox "Country"')) ?? '';
  if (input.page.text.includes('Saved'))
    return {
      probabilities: { 'op:DONE': 0.95, 'op:WAIT': 0.05 },
      unanswered: [],
    };
  if (name !== undefined && !nameLine.includes('='))
    return {
      probabilities: {
        'op:TYPE_TEXT': 0.9,
        'op:CLICK': 0.1,
        [`TYPE_TEXT:${name}`]: 0.9,
      },
      unanswered: [],
    };
  if (country !== undefined && !countryLine.includes('Norway'))
    return {
      probabilities: {
        'op:SELECT': 0.9,
        'op:CLICK': 0.1,
        [`SELECT:${country}:1`]: 0.9,
        [`SELECT:${country}:0`]: 0.1,
      },
      unanswered: [],
    };
  if (save !== undefined)
    return {
      probabilities: {
        'op:CLICK': 0.9,
        'op:DONE': 0.1,
        [`CLICK:${save}`]: 0.9,
      },
      unanswered: [],
    };
  return { probabilities: { 'op:BLOCKED': 0.9 }, unanswered: [] };
};

test.skipIf(executable === null)(
  'fills a form with a native select on the observed nodes and stops at DONE',
  async () => {
    await run({ kind: 'open', url: at('/form') });
    const seen: DecisionInput[] = [];
    const outcome = await runSubgoal(
      {
        step: run,
        mail: async () => ({
          address: async () => 'agent@agents.example.com',
          code: async () => undefined,
        }),
        solve: async () => ({ outcome: 'noChallenge' }),
        decide: async ({ input, questions }) => {
          seen.push(input);
          return everyAnswered(questions, formPolicy(input));
        },
        write: async () => ({ text: 'Ada Lovelace' }),
        trace: passthrough,
        now: () => performance.now(),
      },
      { goal: 'Save the profile: name Ada Lovelace, country Norway' }
    );
    expect(outcome).toMatchObject({
      status: 'done',
      reason: 'done',
      textCalls: 1,
    });
    expect(outcome.steps.map((each) => each.operation)).toEqual([
      'TYPE_TEXT',
      'SELECT',
      'CLICK',
    ]);
    expect(saved).toBe('Ada Lovelace|no');
    // Only what is in the viewport is offered.
    expect(seen[0]?.controls.some((line) => line.includes('Far below'))).toBe(
      false
    );
    expect(outcome.page.snapshot).toContain('Saved');
  }
);

test.skipIf(executable === null)(
  'hands back at a password field without asking the text model',
  async () => {
    await run({ kind: 'open', url: at('/login') });
    let written = 0;
    const outcome = await runSubgoal(
      {
        step: run,
        mail: async () => ({
          address: async () => 'agent@agents.example.com',
          code: async () => undefined,
        }),
        solve: async () => ({ outcome: 'noChallenge' }),
        decide: async ({ input, questions }) => {
          const email = refOf(input, 'textbox "Email"');
          const password = refOf(input, 'textbox "Password"');
          const emailLine =
            input.controls.find((line) => line.includes('textbox "Email"')) ??
            '';
          const target = emailLine.includes('=') ? password : email;
          return everyAnswered(questions, {
            probabilities: {
              'op:TYPE_TEXT': 0.9,
              [`TYPE_TEXT:${target}`]: 0.9,
            },
            unanswered: [],
          });
        },
        write: async () => {
          written++;
          return { text: 'ada@example.com' };
        },
        trace: passthrough,
        now: () => performance.now(),
      },
      { goal: 'Sign in as ada@example.com' }
    );
    expect(outcome.reason).toBe('secret_field');
    expect(written).toBe(1);
    expect(outcome.steps.map((each) => each.operation)).toEqual(['TYPE_TEXT']);
  }
);

test.skipIf(executable === null)(
  'refuses a decision made on a node that has since changed',
  async () => {
    await run({ kind: 'open', url: at('/login') });
    const observed = (await run({ kind: 'observe' })).observed;
    const email = observed?.controls.find(
      (control) => control.name === 'Email'
    );
    if (email === undefined) throw new Error('no email field');
    await expect(
      run({
        kind: 'act',
        act: {
          operation: 'CLICK',
          ref: email.ref,
          expect: { url: at('/login'), role: 'button', name: 'Sign in' },
        },
      })
    ).rejects.toThrow(/^stale:/);
  }
);

test.skipIf(executable === null)(
  'submits a search box that has no button with PRESS Enter',
  async () => {
    await run({ kind: 'open', url: at('/search') });
    const outcome = await runSubgoal(
      {
        step: run,
        mail: async () => ({
          address: async () => 'agent@agents.example.com',
          code: async () => undefined,
        }),
        solve: async () => ({ outcome: 'noChallenge' }),
        decide: async ({ input, questions }) => {
          const search = refOf(input, 'textbox "Search"');
          const searchLine =
            input.controls.find((line) => line.includes('textbox "Search"')) ??
            '';
          if (input.page.text.includes('Results for llamas'))
            return everyAnswered(questions, {
              probabilities: { 'op:DONE': 0.95 },
              unanswered: [],
            });
          if (!searchLine.includes('='))
            return everyAnswered(questions, {
              probabilities: {
                'op:TYPE_TEXT': 0.9,
                [`TYPE_TEXT:${search}`]: 0.9,
              },
              unanswered: [],
            });
          return everyAnswered(questions, {
            probabilities: {
              'op:PRESS': 0.9,
              [`PRESS:${search}`]: 0.9,
              'key:Enter': 0.9,
            },
            unanswered: [],
          });
        },
        write: async () => ({ text: 'llamas' }),
        trace: passthrough,
        now: () => performance.now(),
      },
      { goal: 'Search for llamas' }
    );
    expect(outcome.reason).toBe('done');
    expect(outcome.steps.map((each) => each.operation)).toEqual([
      'TYPE_TEXT',
      'PRESS',
    ]);
    expect(outcome.page.snapshot).toContain('Results for llamas');
  }
);
