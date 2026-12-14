import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import type { Step, Stepped } from '../browse.ts';
import {
  controlsOf,
  headsOf,
  mostTargets,
  parseSnapshot,
} from '../fast/candidates.ts';
import {
  allowedOperations,
  decide,
  defaultConfidence,
  mostQuestion,
  questionsOf,
  sure,
} from '../fast/decision.ts';
import { type Answers, runSubgoal, shortGoal } from '../fast/loop.ts';
import { type Observed, observe } from '../fast/observe.ts';
import { writeField } from '../fast/platform.ts';
import { parseText } from '../fast/text.ts';

const viewport = { width: 1280, height: 800 };

test('field text uses a tool-free quick call and validates the response', async () => {
  const write = writeField(async (call) => {
    expect(call).toMatchObject({
      role: 'quick',
      purpose: 'browser.fast.field_text',
    });
    return '{"text":"Ada"}';
  });
  expect(
    parseText(
      await write({
        goal: 'Enter Ada',
        field: { role: 'textbox', name: 'Name', value: '' },
        page: { title: 'Profile', text: 'Enter your name' },
        recent: [],
      })
    )
  ).toBe('Ada');
});

const snapshot = `- generic [ref=e1] [box=0,0,1280,2000]:
  - heading "Create your account" [level=1] [ref=e2] [box=10,10,400,40]
  - text: Use your work email.
  - textbox "Email" [ref=e3] [box=10,60,300,30]: ada@example.com
  - textbox "Password" [ref=e4] [box=10,100,300,30]
  - combobox "Country" [ref=e5] [box=10,140,300,30]:
    - option "France" [ref=e6]
    - option "Norway" [selected] [ref=e7]
  - combobox "Company" [ref=e8] [box=10,180,300,30]
  - checkbox "I agree" [checked] [ref=e9] [box=10,220,20,20]
  - button "Continue" [ref=e10] [cursor=pointer] [box=10,260,120,40]
  - button "Disabled" [disabled] [ref=e11] [box=10,300,120,40]
  - generic [ref=e12] [cursor=pointer] [box=10,340,120,40]: Open menu
  - generic "Row" [ref=e13] [box=10,380,120,40]
  - link "Below the fold" [ref=e14] [cursor=pointer] [box=10,1500,120,20]:
    - /url: /later
  - link "Escaped \\"quote\\"" [ref=e15] [box=10,420,120,20]`;

test('parses refs, states, values, boxes and the select an option sits in', () => {
  const nodes = parseSnapshot(snapshot);
  const email = nodes.find((node) => node.ref === 'e3');
  expect(email).toMatchObject({
    role: 'textbox',
    name: 'Email',
    value: 'ada@example.com',
    box: { x: 10, y: 60, width: 300, height: 30 },
  });
  expect(nodes.find((node) => node.ref === 'e7')).toMatchObject({
    role: 'option',
    states: ['selected'],
    parentRef: 'e5',
  });
  expect(nodes.find((node) => node.ref === 'e15')?.name).toBe(
    'Escaped "quote"'
  );
  expect(nodes.some((node) => node.role.startsWith('/'))).toBe(false);
});

test('keeps visible enabled controls, each with the operations it allows', () => {
  const controls = controlsOf(parseSnapshot(snapshot), viewport);
  const byRef = Object.fromEntries(
    controls.map((control) => [control.ref, control.operations])
  );
  expect(byRef).toEqual({
    e3: ['TYPE_TEXT'],
    e4: ['TYPE_TEXT'],
    e5: ['SELECT'],
    e8: ['CLICK', 'TYPE_TEXT'],
    e9: ['CLICK'],
    e10: ['CLICK'],
    e15: ['CLICK'],
  });
  expect(controls.find((control) => control.ref === 'e5')).toMatchObject({
    value: 'Norway',
    options: ['France', 'Norway'],
  });
});

test('a generic element counts only with a pointer cursor and a name', () => {
  const nodes =
    parseSnapshot(`- generic "Open menu" [ref=e1] [cursor=pointer] [box=0,0,10,10]
- generic [ref=e2] [cursor=pointer] [box=0,0,10,10]
- generic "Plain" [ref=e3] [box=0,0,10,10]`);
  expect(controlsOf(nodes, viewport).map((control) => control.ref)).toEqual([
    'e1',
  ]);
});

test('heads cap their targets and key SELECT by option', () => {
  const many = Array.from(
    { length: 60 },
    (_, index) =>
      `- button "B${index}" [ref=b${index}] [box=0,${index * 10},10,10]`
  ).join('\n');
  const heads = headsOf(
    controlsOf(parseSnapshot(`${many}\n${snapshot}`), viewport)
  );
  expect(heads.CLICK).toHaveLength(mostTargets.CLICK);
  expect(heads.SELECT).toEqual([
    { key: 'e5:0', ref: 'e5', option: 'France' },
    { key: 'e5:1', ref: 'e5', option: 'Norway' },
  ]);
});

test('one cycle asks one question per allowed operation and per target', () => {
  const controls = controlsOf(parseSnapshot(snapshot), viewport);
  const heads = headsOf(controls);
  expect(allowedOperations(heads)).toEqual([
    'CLICK',
    'TYPE_TEXT',
    'SELECT',
    'SCROLL_UP',
    'SCROLL_DOWN',
    'WAIT',
    'DONE',
    'BLOCKED',
  ]);
  const questions = questionsOf(heads, controls);
  expect(Object.keys(questions)).toHaveLength(8 + 4 + 3 + 2);
  expect(questions['CLICK:e10']).toContain('[e10] button "Continue"');
  expect(questions['SELECT:e5:0']).toContain('"France"');
  for (const question of Object.values(questions))
    expect(question.length).toBeLessThanOrEqual(500);
});

test('a long option label is cut so its question stays within the limit', () => {
  const label = `Plan ${'x'.repeat(600)}`;
  const controls = controlsOf(
    parseSnapshot(`- combobox "Plan" [ref=e1] [box=0,0,100,20]:
  - option "${label}" [ref=e2]
  - option "Free" [ref=e3]`),
    viewport
  );
  const heads = headsOf(controls);
  const question = questionsOf(heads, controls)['SELECT:e1:0'];
  expect(question?.length).toBeLessThanOrEqual(mostQuestion);
  expect(question).toContain('"Plan xxx');
  expect(question).toEndWith('the single best choice now?');
  expect(heads.SELECT[0]?.option).toBe(label);
});

test('an operation without targets is not offered', () => {
  const heads = { CLICK: [], TYPE_TEXT: [], SELECT: [] };
  expect(allowedOperations(heads)).toEqual([
    'SCROLL_UP',
    'SCROLL_DOWN',
    'WAIT',
    'DONE',
    'BLOCKED',
  ]);
});

test('reads only the chosen operation’s head, and an unanswered head decides nothing', () => {
  const heads = {
    CLICK: [
      { key: 'e10', ref: 'e10' },
      { key: 'e9', ref: 'e9' },
    ],
    TYPE_TEXT: [{ key: 'e3', ref: 'e3' }],
    SELECT: [],
  };
  const operationsAnswered = {
    'op:CLICK': 0.8,
    'op:TYPE_TEXT': 0.3,
    'op:SCROLL_UP': 0,
    'op:SCROLL_DOWN': 0,
    'op:WAIT': 0,
    'op:DONE': 0.05,
    'op:BLOCKED': 0,
  };
  const decision = decide(heads, {
    ...operationsAnswered,
    'CLICK:e10': 0.9,
    'CLICK:e9': 0.2,
    'TYPE_TEXT:e3': 0.99,
  });
  expect(decision).toMatchObject({
    kind: 'act',
    operation: 'CLICK',
    target: { ref: 'e10' },
  });
  if (decision.kind !== 'act') throw new Error('expected an action');
  expect(decision.operationPick.margin).toBeCloseTo(0.5);
  expect(sure(decision, defaultConfidence)).toBe(true);
  expect(decide(heads, { ...operationsAnswered, 'CLICK:e10': 0.9 })).toEqual({
    kind: 'unanswered',
    why: '1 of 2 CLICK target questions went unanswered',
  });
  expect(decide(heads, { 'op:CLICK': 0.8 })).toEqual({
    kind: 'unanswered',
    why: '6 of 7 operation questions went unanswered',
  });
  expect(decide(heads, {})).toMatchObject({ kind: 'unanswered' });
});

test('a close call between operations is not sure', () => {
  const heads = { CLICK: [], TYPE_TEXT: [], SELECT: [] };
  const decision = decide(heads, {
    'op:SCROLL_UP': 0,
    'op:SCROLL_DOWN': 0,
    'op:WAIT': 0.5,
    'op:DONE': 0.45,
    'op:BLOCKED': 0,
  });
  if (decision.kind !== 'act') throw new Error('expected an action');
  expect(sure(decision, defaultConfidence)).toBe(false);
});

test('the text model answers one string, or null when the goal gives none', () => {
  expect(parseText({ text: 'Ada' })).toBe('Ada');
  expect(parseText({ text: null })).toBeUndefined();
  expect(parseText({ text: '  ' })).toBeUndefined();
  expect(() => parseText({ text: 'Ada', also: 'x' })).toThrow();
  expect(() => parseText('Ada')).toThrow();
});

test('an observation sees a human check, and its fingerprint follows values', () => {
  const base = { url: 'https://x.test/', title: 'X', viewport, secrets: [] };
  const plain = observe({ ...base, snapshot });
  expect(plain.challenge).toBe(false);
  expect(plain.text).toContain('Use your work email.');
  const typed = observe({
    ...base,
    snapshot: snapshot.replace('ada@example.com', 'grace@example.com'),
  });
  expect(typed.fingerprint).not.toBe(plain.fingerprint);
  expect(
    observe({
      ...base,
      snapshot: `- iframe "Widget containing a Cloudflare security challenge" [ref=e1] [box=0,0,300,60]`,
    }).challenge
  ).toBe(true);
});

test('text and a human check below the viewport don’t count as seen', () => {
  const seen = observe({
    url: 'https://x.test/',
    title: 'X',
    viewport,
    secrets: [],
    snapshot: `- paragraph [ref=e1] [box=0,1500,300,20]:
  - text: Saved
- paragraph [ref=e2] [box=0,10,300,20]:
  - text: Draft
- iframe "reCAPTCHA" [ref=e3] [box=0,1600,300,60]`,
  });
  expect(seen.text).toBe('Draft');
  expect(seen.challenge).toBe(false);
});

/** A scripted browser and models for the loop: each observation in turn, and the answers to give. */
const scripted = ({
  pages,
  answers,
  texts = [],
  failWith,
}: {
  readonly pages: readonly Observed[];
  readonly answers: readonly Readonly<Record<string, number>>[];
  readonly texts?: readonly unknown[];
  readonly failWith?: string;
}) => {
  const steps: Step[] = [];
  let page = 0;
  let asked = 0;
  let written = 0;
  const current = (): Stepped => {
    const observed = pages[Math.min(page, pages.length - 1)];
    if (observed === undefined) throw new Error('no page');
    return { url: observed.url, title: observed.title, observed };
  };
  return {
    steps,
    ports: {
      mail: async () => ownMail(),
      solve: async () => ({ outcome: 'unsolvable' }),
      step: async (action: Step): Promise<Stepped> => {
        steps.push(action);
        if (action.kind === 'act') {
          if (failWith !== undefined) throw new Error(failWith);
          page++;
        }
        if (action.kind === 'snapshot')
          return { url: 'https://x.test/', title: 'X', snapshot: 'final' };
        return current();
      },
      // Like Jev: every question gets an answer, 0 unless the script says otherwise.
      decide: async ({
        questions,
      }: {
        readonly questions: Readonly<Record<string, string>>;
      }): Promise<Answers> => ({
        probabilities: {
          ...Object.fromEntries(Object.keys(questions).map((key) => [key, 0])),
          ...answers[asked++],
        },
        unanswered: [],
      }),
      write: async () => texts[written++],
      trace: passthrough,
      now: () => 0,
    },
  };
};

const page = (body: string, secrets: readonly string[] = []) =>
  observe({
    url: 'https://x.test/',
    title: 'X',
    viewport,
    secrets,
    snapshot: body,
  });

const form = page(`- textbox "Name" [ref=e1] [box=0,0,100,20]
- button "Save" [ref=e2] [box=0,30,100,20]`);

test('the loop types what the text model wrote, clicks, and hands back on DONE', async () => {
  const filled = page(`- textbox "Name" [ref=e1] [box=0,0,100,20]: Ada
- button "Save" [ref=e2] [box=0,30,100,20]`);
  const saved = page(`- text: Saved`);
  const { ports, steps } = scripted({
    pages: [form, filled, saved],
    answers: [
      { 'op:TYPE_TEXT': 0.9, 'op:CLICK': 0.2, 'TYPE_TEXT:e1': 0.95 },
      {
        'op:CLICK': 0.9,
        'op:TYPE_TEXT': 0.1,
        'CLICK:e2': 0.9,
        'CLICK:e1': 0.1,
      },
      { 'op:DONE': 0.9, 'op:WAIT': 0.1 },
    ],
    texts: [{ text: 'Ada' }],
  });
  const outcome = await runSubgoal(ports, { goal: 'Save the name Ada' });
  expect(outcome).toMatchObject({
    status: 'done',
    reason: 'done',
    decisions: 3,
    textCalls: 1,
    page: { snapshot: 'final' },
  });
  expect(steps.map((each) => each.kind)).toEqual([
    'observe',
    'act',
    'act',
    'snapshot',
  ]);
  expect(steps[1]).toEqual({
    kind: 'act',
    act: {
      operation: 'TYPE_TEXT',
      ref: 'e1',
      text: 'Ada',
      expect: { url: 'https://x.test/', role: 'textbox', name: 'Name' },
    },
  });
});

test('a password field hands back before any model writes', async () => {
  const login = page(
    `- textbox "Password" [ref=e1] [box=0,0,100,20]
- button "Sign in" [ref=e2] [box=0,30,100,20]`,
    ['e1']
  );
  const { ports, steps } = scripted({
    pages: [login],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'op:CLICK': 0.1, 'TYPE_TEXT:e1': 0.9 }],
    texts: [{ text: 'hunter2' }],
  });
  const outcome = await runSubgoal(ports, { goal: 'Sign in' });
  expect(outcome.reason).toBe('secret_field');
  expect(outcome.textCalls).toBe(0);
  expect(steps.some((each) => each.kind === 'act')).toBe(false);
});

test('a sign-up form with its password still empty is never done: it hands back for the password', async () => {
  // As on a live sign-up: name and email typed, then DONE with the password empty.
  const typed = page(
    `- textbox "Full name" [ref=e1] [box=0,0,100,20]: Timmy
- textbox "Email" [ref=e2] [box=0,30,100,20]: timmy@agents.test
- textbox "Password" [ref=e3] [box=0,60,100,20]
- button "Create account" [ref=e4] [box=0,90,100,20]`,
    ['e3']
  );
  const { ports, steps } = scripted({
    pages: [typed],
    answers: [{ 'op:DONE': 0.77, 'op:CLICK': 0.1 }],
  });
  const outcome = await runSubgoal(ports, {
    goal: 'Sign up for Fastmail; stop when it asks for a password',
  });
  expect(outcome).toMatchObject({
    status: 'handed_back',
    reason: 'secret_field',
  });
  expect(outcome.detail).toContain('ref e3');
  expect(steps.some((each) => each.kind === 'act')).toBe(false);

  // Once the password is pasted, DONE is done.
  const pasted = page(
    `- textbox "Full name" [ref=e1] [box=0,0,100,20]: Timmy
- textbox "Password" [ref=e3] [box=0,60,100,20]: secret-value
- button "Create account" [ref=e4] [box=0,90,100,20]`,
    ['e3']
  );
  const after = scripted({ pages: [pasted], answers: [{ 'op:DONE': 0.9 }] });
  expect((await runSubgoal(after.ports, { goal: 'x' })).reason).toBe('done');
});

test('an unsure decision, BLOCKED and a human check hand back', async () => {
  const unsure = scripted({
    pages: [form],
    answers: [{ 'op:CLICK': 0.4, 'op:TYPE_TEXT': 0.38, 'CLICK:e2': 0.9 }],
  });
  expect((await runSubgoal(unsure.ports, { goal: 'x' })).reason).toBe('unsure');
  const blocked = scripted({ pages: [form], answers: [{ 'op:BLOCKED': 0.9 }] });
  expect((await runSubgoal(blocked.ports, { goal: 'x' })).reason).toBe(
    'blocked'
  );
  const captcha = scripted({
    pages: [page(`- iframe "reCAPTCHA" [ref=e1] [box=0,0,300,60]`)],
    answers: [],
  });
  expect((await runSubgoal(captcha.ports, { goal: 'x' })).reason).toBe(
    'captcha'
  );
});

test('a value the goal does not give hands back', async () => {
  const { ports } = scripted({
    pages: [form],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 }],
    texts: [{ text: null }],
  });
  expect((await runSubgoal(ports, { goal: 'Save it' })).reason).toBe('no_text');
});

test('actions that change nothing hand back as no progress', async () => {
  const { ports } = scripted({
    pages: [form, form, form, form],
    answers: Array.from({ length: 4 }, () => ({
      'op:CLICK': 0.9,
      'CLICK:e2': 0.9,
      'CLICK:e1': 0.1,
    })),
  });
  const outcome = await runSubgoal(ports, { goal: 'x' });
  expect(outcome.reason).toBe('no_progress');
  expect(outcome.steps).toHaveLength(3);
});

test('a stale decision observes again, and repeated stale errors or failures hand back instead of spinning', async () => {
  const stale = scripted({
    pages: [form],
    answers: Array.from({ length: 5 }, () => ({
      'op:CLICK': 0.9,
      'CLICK:e2': 0.9,
    })),
    failWith: 'stale: the element changed since the decision',
  });
  const outcome = await runSubgoal(stale.ports, { goal: 'x', maxSteps: 10 });
  expect(outcome.reason).toBe('failing');
  expect(outcome.steps).toHaveLength(2);
  expect(outcome.steps.every((each) => each.stale === true)).toBe(true);
  const failing = scripted({
    pages: [form],
    answers: Array.from({ length: 3 }, () => ({
      'op:CLICK': 0.9,
      'CLICK:e2': 0.9,
    })),
    failWith: 'Timeout 2500ms exceeded',
  });
  expect((await runSubgoal(failing.ports, { goal: 'x' })).reason).toBe(
    'failing'
  );
});

test('non-editable custom ARIA comboboxes strip TYPE_TEXT and focus toggles do not change the fingerprint', () => {
  const unfocused = observe({
    url: 'https://x.test/',
    title: 'X',
    viewport,
    secrets: [],
    nonEditable: ['f26e92'],
    snapshot: `- textbox "First name" [ref=f26e36] [box=10,10,200,30]
- combobox "Month" [ref=f26e92] [box=10,50,200,30]`,
  });
  expect(
    unfocused.controls.find((each) => each.ref === 'f26e92')?.operations
  ).toEqual(['CLICK']);
  const focused = observe({
    url: 'https://x.test/',
    title: 'X',
    viewport,
    secrets: [],
    nonEditable: ['f26e92'],
    snapshot: `- textbox "First name" [active] [ref=f26e36] [box=10,10,200,30]
- combobox "Month" [ref=f26e92] [box=10,50,200,30]`,
  });
  expect(focused.fingerprint).toBe(unfocused.fingerprint);
});

test('the solver’s reason gets the goal without URLs or email addresses', () => {
  expect(
    shortGoal(
      'Sign up at https://slack.com/get-started?x=1 with ada@example.com;\n stop at the code'
    )
  ).toBe('Sign up at a page with an email address; stop at the code');
});

const signUp = page(
  `- textbox "Work email" [ref=e1] [box=0,0,100,20]
- button "Continue" [ref=e2] [box=0,30,100,20]`
);

const ownMail = (codes: readonly (string | undefined)[] = []) => {
  let asked = 0;
  return {
    address: async () => 'jev-agent@agents.example.com',
    code: async () => codes[asked++],
    entered: () => {},
  };
};

test('an email field gets the agent’s own address without the text model', async () => {
  const { ports, steps } = scripted({
    pages: [signUp, signUp],
    answers: [
      { 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 },
      { 'op:BLOCKED': 0.9 },
    ],
  });
  const outcome = await runSubgoal(
    { ...ports, mail: async () => ownMail() },
    { goal: 'Sign up for a new Slack workspace' }
  );
  expect(outcome.textCalls).toBe(0);
  expect(steps[1]).toMatchObject({
    kind: 'act',
    act: { operation: 'TYPE_TEXT', text: 'jev-agent@agents.example.com' },
  });
});

test('a code field waits for the code in the agent’s mailbox and types it key by key', async () => {
  const codePage = observe({
    url: 'https://x.test/',
    title: 'X',
    viewport,
    secrets: [],
    codes: ['e1'],
    snapshot: `- textbox "Code" [ref=e1] [box=0,0,100,20]`,
  });
  const { ports, steps } = scripted({
    pages: [codePage, page('- text: Welcome')],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 }, { 'op:DONE': 0.9 }],
  });
  const outcome = await runSubgoal(
    { ...ports, mail: async () => ownMail(['123456']) },
    { goal: 'Finish signing up' }
  );
  expect(outcome.reason).toBe('done');
  expect(steps[1]).toMatchObject({
    act: { operation: 'TYPE_TEXT', text: '123456', keys: true },
  });
  expect(JSON.stringify(outcome.steps)).not.toContain('123456');
  expect(steps.at(-1)).toEqual({ kind: 'snapshot', hidden: ['123456'] });
  const late = scripted({
    pages: [codePage],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 }],
  });
  expect(
    (
      await runSubgoal(
        { ...late.ports, mail: async () => ownMail([undefined]) },
        { goal: 'Finish signing up' }
      )
    ).reason
  ).toBe('no_code');
});

test('fields named for an email or a verification code count as such', () => {
  const seen = page(`- textbox "Email address" [ref=e1] [box=0,0,100,20]
- textbox "Enter code" [ref=e2] [box=0,30,100,20]
- textbox "Promo code" [ref=e3] [box=0,60,100,20]`);
  expect(seen.emails).toEqual(['e1']);
  expect(seen.codes).toEqual(['e2']);
});

test('a human check is solved in the loop, and the loop presses on to the page’s own Continue', async () => {
  const checked = page(`- iframe "reCAPTCHA" [ref=e1] [box=0,0,300,60]
- button "Continue" [ref=e2] [box=0,80,100,20]`);
  const signedUp = page('- text: Check your email');
  const solved: string[] = [];
  const { ports, steps } = scripted({
    pages: [checked, checked, signedUp],
    answers: [{ 'op:CLICK': 0.9, 'CLICK:e2': 0.9 }, { 'op:DONE': 0.9 }],
  });
  const outcome = await runSubgoal(
    {
      ...ports,
      solve: async (reason) => {
        solved.push(reason);
        return { outcome: 'injected' };
      },
    },
    { goal: 'Sign up for Slack' }
  );
  expect(solved).toHaveLength(1);
  expect(outcome.reason).toBe('done');
  expect(outcome.steps.map((each) => each.operation)).toEqual([
    'SOLVE_CAPTCHA',
    'CLICK',
  ]);
  expect(steps.filter((each) => each.kind === 'act')).toHaveLength(1);
});

test('a human check the solver can’t clear hands back once', async () => {
  const checked = page(`- iframe "reCAPTCHA" [ref=e1] [box=0,0,300,60]`);
  let calls = 0;
  const { ports } = scripted({ pages: [checked], answers: [] });
  const outcome = await runSubgoal(
    {
      ...ports,
      solve: async () => {
        calls++;
        return { outcome: 'unsolvable' };
      },
    },
    { goal: 'Sign up for Slack' }
  );
  expect(calls).toBe(1);
  expect(outcome.reason).toBe('captcha');
  expect(outcome.detail).toContain('unsolvable');
});

test('a subgoal that needs no mail runs while the mailbox is down; an email field hands back', async () => {
  const down = async () => {
    throw new Error('mailbox unavailable');
  };
  const saved = scripted({
    pages: [form, page('- text: Saved')],
    answers: [{ 'op:CLICK': 0.9, 'CLICK:e2': 0.9 }, { 'op:DONE': 0.9 }],
  });
  expect(
    (await runSubgoal({ ...saved.ports, mail: down }, { goal: 'Save it' }))
      .reason
  ).toBe('done');
  const signing = scripted({
    pages: [signUp],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 }],
  });
  const outcome = await runSubgoal(
    { ...signing.ports, mail: down },
    { goal: 'Sign up for Slack' }
  );
  expect(outcome.reason).toBe('no_mailbox');
  expect(outcome.detail).toContain('mailbox unavailable');
  expect(signing.steps.some((each) => each.kind === 'act')).toBe(false);
});

test('a final snapshot that fails keeps the steps taken and says the page is unavailable', async () => {
  const { ports } = scripted({
    pages: [form, page('- text: Saved')],
    answers: [{ 'op:CLICK': 0.9, 'CLICK:e2': 0.9 }, { 'op:DONE': 0.9 }],
  });
  const outcome = await runSubgoal(
    {
      ...ports,
      step: async (action) => {
        if (action.kind === 'snapshot')
          throw new Error('your owner is driving the screen');
        return ports.step(action);
      },
    },
    { goal: 'Save it' }
  );
  expect(outcome.reason).toBe('done');
  expect(outcome.steps.map((each) => each.operation)).toEqual(['CLICK']);
  expect(outcome.page).toEqual({
    unavailable: 'your owner is driving the screen',
  });
});

test('a step budget that is not a whole number from 1 is refused before any step', async () => {
  for (const maxSteps of [Number.NaN, Number.POSITIVE_INFINITY, 0, 2.5]) {
    const { ports, steps } = scripted({ pages: [form], answers: [] });
    await expect(runSubgoal(ports, { goal: 'x', maxSteps })).rejects.toThrow(
      'maxSteps'
    );
    expect(steps).toEqual([]);
  }
});

test('a text model that fails is told apart from a goal that gives no value', async () => {
  const failed = scripted({
    pages: [form],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 }],
  });
  const outcome = await runSubgoal(
    {
      ...failed.ports,
      write: async () => {
        throw new Error('the text model stopped before answering');
      },
    },
    { goal: 'Save the name Ada' }
  );
  expect(outcome.reason).toBe('text_failed');
  expect(outcome.detail).toContain('stopped before answering');
  const invalid = scripted({
    pages: [form],
    answers: [{ 'op:TYPE_TEXT': 0.9, 'TYPE_TEXT:e1': 0.9 }],
    texts: [{ name: 'Ada' }],
  });
  expect(
    (await runSubgoal(invalid.ports, { goal: 'Save the name Ada' })).reason
  ).toBe('text_failed');
});
