import { expect, test } from 'bun:test';
import type { Stepped } from '../../../behavior/capabilities/browser/browse.ts';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import {
  type Recorded,
  type Recording,
  replay,
} from '../../../behavior/capabilities/skills/replay.ts';
import { codeSource, logIn } from '../skill.ts';

const skills: readonly Listed[] = [{ source: 'macro', skill: logIn }];
const item = {
  teamId: 'team-1',
  itemId: 'item-1',
  name: 'Linear',
  kind: 'login' as const,
};
const site = 'https://linear.app/login';
const at = '2026-12-01T12:00:00Z';

const page = (url: string, snapshot: string): Stepped => ({
  url,
  title: 'Linear',
  snapshot,
});
const form = page(
  site,
  '- textbox "Email" [ref=e3]\n- button "Continue" [ref=e4]'
);
const password = page(
  site,
  '- textbox "Password" [ref=e5]\n- button "Log in" [ref=e6]'
);
const home = page('https://linear.app/team/inbox', '- link "Inbox" [ref=e9]');

const done = (at: Stepped) => ({
  status: 'done' as const,
  reason: 'done' as const,
  detail: 'there',
  page: at,
});
const secret = (at: Stepped, detail: string) => ({
  status: 'handed_back' as const,
  reason: 'secret_field' as const,
  detail,
  page: at,
});

const start: readonly Recorded[] = [
  { call: 'vault.usable', item, result: true },
  { call: 'open', url: site, result: form },
  {
    call: 'subgoal',
    request: {
      goal: 'Get to the sign-in form of linear.app (open "Sign in" or "Log in" if you need to); stop when the email or username field shows.',
    },
    result: done(form),
  },
  {
    call: 'paste',
    secret: { item, field: 'username' },
    where: 'the email or username field',
    result: form,
  },
  {
    call: 'subgoal',
    request: {
      goal: 'Go on to the password (press Continue or Next if there is no password field yet); stop when the password field shows.',
    },
    result: secret(password, 'a password goes in e5: paste it'),
  },
  {
    call: 'paste',
    secret: { item, field: 'password' },
    where: 'the password field',
    result: password,
  },
  {
    call: 'mailbox.expect',
    expected: { fromDomain: 'linear.app', until: '2026-12-01T12:30:00.000Z' },
  },
];
const submit = {
  goal: 'Submit the sign-in form; stop when you are signed in, or when it asks for a code.',
};

const recording = (steps: readonly Recorded[]): Recording => ({
  skill: 'log-in',
  input: { site, item },
  at,
  steps,
});

test('signs in with a pasted username and password, and proves it on the page', async () => {
  const replayed = await replay(
    skills,
    recording([
      ...start,
      { call: 'subgoal', request: submit, result: done(home) },
      { call: 'page', result: home },
      {
        call: 'verify',
        claim: 'signed in',
        proof: { urlIncludes: 'linear.app', noFields: ['password', 'code'] },
        page: home,
      },
    ])
  );
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.unused).toBe(0);
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { url: 'https://linear.app/team/inbox', account: 'Linear' },
  });
});

test('takes an emailed code for the second step', async () => {
  const code = page(
    site,
    '- text "We emailed you a code"\n- textbox "Code" [ref=e7]'
  );
  const replayed = await replay(
    skills,
    recording([
      ...start,
      {
        call: 'subgoal',
        request: submit,
        result: secret(code, 'a password or code goes in e7: paste it'),
      },
      {
        call: 'mailbox.code',
        query: { from: 'linear', since: at },
        result: '482913',
      },
      { call: 'enter', value: '482913', where: 'the code field', result: code },
      {
        call: 'subgoal',
        request: { goal: 'Submit the code; stop when you are signed in.' },
        result: done(home),
      },
      { call: 'page', result: home },
      {
        call: 'verify',
        claim: 'signed in',
        proof: { urlIncludes: 'linear.app', noFields: ['password', 'code'] },
        page: home,
      },
    ])
  );
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome.kind).toBe('ok');
});

test('pastes an authenticator code from the vault when the page asks for one', async () => {
  const totp = page(
    site,
    '- text "Enter the code from your authenticator app"\n- textbox "Code" [ref=e7]'
  );
  const replayed = await replay(
    skills,
    recording([
      ...start,
      { call: 'subgoal', request: submit, result: secret(totp, 'code') },
      {
        call: 'paste',
        secret: { item, code: true },
        where: 'the code field',
        result: totp,
      },
      {
        call: 'subgoal',
        request: { goal: 'Submit the code; stop when you are signed in.' },
        result: done(home),
      },
      { call: 'page', result: home },
      {
        call: 'verify',
        claim: 'signed in',
        proof: { urlIncludes: 'linear.app', noFields: ['password', 'code'] },
        page: home,
      },
    ])
  );
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome.kind).toBe('ok');
});

test('fails when the site still shows the password field', async () => {
  const replayed = await replay(
    skills,
    recording([
      ...start,
      { call: 'subgoal', request: submit, result: done(password) },
      { call: 'page', result: password },
      {
        call: 'verify',
        claim: 'signed in',
        proof: { urlIncludes: 'linear.app', noFields: ['password', 'code'] },
        page: password,
      },
    ])
  );
  expect(replayed.ran.outcome).toMatchObject({
    kind: 'failed',
    error: 'not signed in: the page still has a "password" field',
  });

  // The fast loop hands a cleared password field back rather than call it
  // done: still a refused password, never a wait for a code.
  const handedBack = await replay(
    skills,
    recording([
      ...start,
      {
        call: 'subgoal',
        request: submit,
        result: secret(password, 'a password field is still empty'),
      },
      { call: 'page', result: password },
      {
        call: 'verify',
        claim: 'signed in',
        proof: { urlIncludes: 'linear.app', noFields: ['password', 'code'] },
        page: password,
      },
    ])
  );
  expect(handedBack.ran.outcome).toMatchObject({
    kind: 'failed',
    error: 'not signed in: the page still has a "password" field',
  });
});

test('is blocked before any step when the vault item is not usable', async () => {
  const replayed = await replay(
    skills,
    recording([{ call: 'vault.usable', item, result: false }])
  );
  expect(replayed.ran.outcome).toEqual({
    kind: 'blocked',
    reason:
      'the vault item is usable: "Linear" isn\'t usable: ask your owner with requestSecretAccess',
  });
});

test('is blocked by a human check it could not pass', async () => {
  const check = page(site, '- text "Verify you are human"');
  const replayed = await replay(
    skills,
    recording([
      ...start.slice(0, 2),
      {
        call: 'subgoal',
        request: {
          goal: 'Get to the sign-in form of linear.app (open "Sign in" or "Log in" if you need to); stop when the email or username field shows.',
        },
        result: {
          status: 'handed_back',
          reason: 'captcha',
          detail: 'a human check',
          page: check,
        },
      },
      {
        call: 'captcha',
        reason:
          'a human check while: Get to the sign-in form of linear.app (open "Sign in" or "Log in" if you need to); stop when the email or username field shows.',
        result: false,
      },
    ])
  );
  expect(replayed.ran.outcome.kind).toBe('blocked');
});

test('takes an emailed code even when the page offers an authenticator instead', () => {
  expect(
    codeSource(
      '- text "We emailed you a code"\n- button "Use authenticator app instead"'
    )
  ).toBe('mailbox');
  expect(
    codeSource('- text "Enter the code from your authenticator app"')
  ).toBe('authenticator');
  expect(codeSource('- textbox "Code"')).toBe('mailbox');
});

test('fails while the page still asks for the code', async () => {
  const wrong = page(
    'https://linear.app/login/code',
    '- text "Incorrect code"\n- textbox "Code" [ref=e7]'
  );
  const replayed = await replay(
    skills,
    recording([
      ...start,
      { call: 'subgoal', request: submit, result: done(wrong) },
      { call: 'page', result: wrong },
      {
        call: 'verify',
        claim: 'signed in',
        proof: { urlIncludes: 'linear.app', noFields: ['password', 'code'] },
        page: wrong,
      },
    ])
  );
  expect(replayed.ran.outcome).toMatchObject({
    kind: 'failed',
    error: 'not signed in: the page still has a "code" field',
  });
});
