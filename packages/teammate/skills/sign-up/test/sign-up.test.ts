import { expect, test } from 'bun:test';
import type { Stepped } from '../../../behavior/capabilities/browser/browse.ts';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import {
  type Recorded,
  replay,
} from '../../../behavior/capabilities/skills/replay.ts';
import { facts, isProviderOnly, mergeProfile, signUp } from '../skill.ts';

const skills: readonly Listed[] = [{ source: 'macro', skill: signUp }];
const site = 'https://www.example.com/';
const at = '2026-12-01T12:00:00Z';
const address = 'ada@agents.example.com';
const item = {
  teamId: 'team-1',
  itemId: 'item-9',
  name: 'www.example.com',
  kind: 'login' as const,
};
const page = (url: string, snapshot: string): Stepped => ({
  url,
  title: 'Example',
  snapshot,
});
const form = page(`${site}signup`, '- textbox "Password" [ref=e5]');
const confirm = page(`${site}signup`, '- textbox "Confirm password" [ref=e6]');
const welcome = page(`${site}welcome`, '- heading "Welcome, Ada"');
const handedBack = (at: Stepped, detail: string) => ({
  status: 'handed_back' as const,
  reason: 'secret_field' as const,
  detail,
  page: at,
});
const done = (at: Stepped) => ({
  status: 'done' as const,
  reason: 'done' as const,
  detail: 'made',
  page: at,
});
const goOn = {
  goal: 'Go on with the sign-up (submit the form); stop when it asks for another password, a code, or the account is made.',
};

const steps: readonly Recorded[] = [
  { call: 'mailbox.address', result: address },
  { call: 'profile', result: { Name: 'Ada Lovelace', 'First name': 'Ada' } },
  {
    call: 'mailbox.expect',
    expected: { fromDomain: 'example.com', until: '2026-12-01T12:30:00.000Z' },
  },
  { call: 'open', url: site, result: page(site, '- link "Sign up" [ref=e1]') },
  {
    call: 'subgoal',
    request: {
      goal: `Open the sign-up form of www.example.com ("Sign up", "Create account", "Get started"), and fill it in with the email ${address}, and, where the form asks, Name: Ada Lovelace; First name: Ada; stop when it asks for a password, asks for a code, or the account is made.`,
    },
    result: handedBack(form, 'a password goes in e5: paste it'),
  },
  {
    call: 'vault.newLogin',
    login: { name: 'www.example.com', url: site, username: address },
    result: item,
  },
  {
    call: 'paste',
    secret: { item, field: 'password' },
    where: 'the password field',
    result: form,
  },
  {
    call: 'subgoal',
    request: goOn,
    result: handedBack(confirm, 'a password goes in e6: paste it'),
  },
  {
    call: 'paste',
    secret: { item, field: 'password' },
    where: 'the empty password confirmation field',
    result: confirm,
  },
  { call: 'subgoal', request: goOn, result: done(welcome) },
  {
    call: 'mailbox.link',
    query: { from: 'example', since: at },
    result: 'https://www.example.com/confirm?t=1',
  },
  { call: 'open', url: 'https://www.example.com/confirm?t=1', result: welcome },
  {
    call: 'subgoal',
    request: {
      goal: 'Confirm the email if the page asks you to press a button; stop when it says the email is confirmed or shows the account.',
    },
    result: done(welcome),
  },
  {
    call: 'verify',
    claim: 'signed up',
    proof: { urlIncludes: 'example.com', noFields: ['password', 'code'] },
    page: welcome,
  },
];

test('opens the site, auto-populates profile facts, creates the vault login once the email form is reached, pastes its password twice, and confirms the email by its link', async () => {
  const replayed = await replay(skills, {
    skill: 'sign-up',
    input: { site },
    at,
    steps,
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.unused).toBe(0);
  expect(replayed.ran.outcome).toEqual({ kind: 'ok', output: { item } });
});

const codePage = page(
  `${site}verify`,
  '- text "Enter the code we emailed"\n- textbox "Code" [ref=e8]'
);
const verified = {
  call: 'verify' as const,
  claim: 'signed up',
  proof: { urlIncludes: 'example.com', noFields: ['password', 'code'] },
  page: welcome,
};

test('takes the emailed code when the page asks for one, and asks the owner when none comes', async () => {
  const toCode: readonly Recorded[] = [
    ...steps.slice(0, 9),
    {
      call: 'subgoal',
      request: goOn,
      result: handedBack(codePage, 'a password or code goes in e8: paste it'),
    },
  ];
  const typed = await replay(skills, {
    skill: 'sign-up',
    input: { site },
    at,
    steps: [
      ...toCode,
      {
        call: 'mailbox.code',
        query: { from: 'example', since: at },
        result: '552211',
      },
      {
        call: 'enter',
        value: '552211',
        where: 'the verification code field',
        result: welcome,
      },
      {
        call: 'subgoal',
        request: { goal: 'Submit the code; stop when the account shows.' },
        result: done(welcome),
      },
      verified,
    ],
  });
  expect(typed.divergence).toBeUndefined();
  expect(typed.ran.outcome.kind).toBe('ok');
  const none = await replay(skills, {
    skill: 'sign-up',
    input: { site },
    at,
    steps: [
      ...toCode,
      {
        call: 'mailbox.code',
        query: { from: 'example', since: at },
        result: undefined,
      },
      {
        call: 'chat.ask',
        question: `I signed up to www.example.com as ${address}, but no confirmation code came. Should I try again later?`,
      },
    ],
  });
  expect(none.ran.outcome.kind).toBe('needs_owner');
});

test('opens no link to another site, and checks the account as it is (the fast loop may have typed the code)', async () => {
  const replayed = await replay(skills, {
    skill: 'sign-up',
    input: { site },
    at,
    steps: [
      ...steps.slice(0, 10),
      {
        call: 'mailbox.link',
        query: { from: 'example', since: at },
        result: 'https://tracker.mail.test/confirm?t=1',
      },
      verified,
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome.kind).toBe('ok');
});

test("is blocked when the fast loop's code never came", async () => {
  const replayed = await replay(skills, {
    skill: 'sign-up',
    input: { site },
    at,
    steps: [
      ...steps.slice(0, 9),
      {
        call: 'subgoal',
        request: goOn,
        result: {
          status: 'handed_back',
          reason: 'no_code',
          detail: 'no code in 2 minutes',
          page: codePage,
        },
      },
    ],
  });
  expect(replayed.ran.outcome).toMatchObject({
    kind: 'blocked',
    reason: 'no_code: no code in 2 minutes',
  });
});

test('stops as blocked before creating a stray vault login when a site only offers third-party sign-in', async () => {
  const oauthOnly = page(
    site,
    [
      '- heading "Sign in" [level=1]',
      '- button "Continue with Google" [ref=f1e1]',
      '- button "Continue with Microsoft" [ref=f1e2]',
    ].join('\n')
  );
  const replayed = await replay(skills, {
    skill: 'sign-up',
    input: { site },
    at,
    steps: [
      { call: 'mailbox.address', result: address },
      { call: 'profile', result: { Name: 'Ada' } },
      {
        call: 'mailbox.expect',
        expected: {
          fromDomain: 'example.com',
          until: '2026-12-01T12:30:00.000Z',
        },
      },
      { call: 'open', url: site, result: oauthOnly },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.unused).toBe(0);
  expect(replayed.ran.outcome.kind).toBe('blocked');
  expect(
    replayed.decisions.some((step) => step.call === 'vault.newLogin')
  ).toBe(false);
});

test('provider-only detection distinguishes OAuth-only screens from email forms and mixed landing pages', () => {
  expect(
    isProviderOnly(
      '- button "Continue with Google" [ref=e1]\n- button "Continue with Microsoft" [ref=e2]'
    )
  ).toBe(true);
  expect(
    isProviderOnly(
      '- button "Continue with Google" [ref=e1]\n- textbox "Email" [ref=e2]'
    )
  ).toBe(false);
  expect(
    isProviderOnly(
      '- button "Continue with Google" [ref=e1]\n- button "Continue with email" [ref=e2]'
    )
  ).toBe(false);
  expect(isProviderOnly('- link "Sign up" [ref=e1]')).toBe(false);
});

test('profile facts merge explicit overrides over defaults and go into the form goal by name', () => {
  expect(
    mergeProfile(
      { Name: 'Ada Lovelace', 'First name': 'Ada' },
      { 'first name': 'Sable', Birthday: '1994-05-17' }
    )
  ).toEqual({
    Name: 'Ada Lovelace',
    'first name': 'Sable',
    Birthday: '1994-05-17',
  });
  expect(facts(undefined)).toBe('');
  expect(facts({ 'First name': 'Sable', Birthday: '1994-05-17' })).toBe(
    ', and, where the form asks, First name: Sable; Birthday: 1994-05-17'
  );
});
