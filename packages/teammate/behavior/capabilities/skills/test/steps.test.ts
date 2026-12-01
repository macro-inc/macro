import { describe, expect, test } from 'bun:test';
import type { Step, Stepped } from '../../browser/browse.ts';
import type { Mailbox } from '../../mailbox/macro.ts';
import { codeIn, linkIn, locatedRef, realKit } from '../steps.ts';
import { claudeSubgoal, parseChoice, refused, stepOf } from '../subgoal.ts';

const snapshot = [
  '- textbox "Email" [ref=e1]',
  '- textbox "Password" [ref=e2]',
  '- button "Continue" [ref=e3]',
].join('\n');
const page = (url: string, text = snapshot): Stepped => ({
  url,
  title: 'Site',
  snapshot: text,
});

describe('mail', () => {
  test('finds the code near the word code, not another number', () => {
    expect(codeIn('Order 2026\nYour verification code is 482913.')).toBe(
      '482913'
    );
    expect(codeIn('Your code: AB12CD')).toBe('AB12CD');
    expect(codeIn('Hello there')).toBeUndefined();
  });

  test('finds the confirmation link before any other', () => {
    expect(
      linkIn('See https://site.test/pricing or https://site.test/confirm?t=1.')
    ).toBe('https://site.test/confirm?t=1.');
    expect(linkIn('https://site.test/a')).toBe('https://site.test/a');
    expect(linkIn('no links')).toBeUndefined();
  });
});

describe('locating a field', () => {
  test('takes only a ref that is on the page', () => {
    expect(locatedRef('{"ref":"e2"}', snapshot)).toBe('e2');
    expect(locatedRef('Sure: {"ref":"e9"}', snapshot)).toBeUndefined();
    expect(locatedRef('{"none":true}', snapshot)).toBeUndefined();
    expect(locatedRef('nonsense', snapshot)).toBeUndefined();
  });
});

describe('a subgoal on the Claude path', () => {
  test('parses one choice, and refuses refs not on the page and typing into a password field', () => {
    expect(parseChoice('{"act":"click","ref":"e3"}')).toEqual({
      act: 'click',
      ref: 'e3',
    });
    expect(parseChoice('{"act":"fly"}')).toBeUndefined();
    expect(refused({ act: 'click', ref: 'e7' }, snapshot)?.reason).toBe(
      'unsure'
    );
    expect(
      refused({ act: 'fill', ref: 'e2', value: 'x' }, snapshot)?.reason
    ).toBe('secret_field');
    expect(
      refused({ act: 'fill', ref: 'e1', value: 'a@b.c' }, snapshot)
    ).toBeUndefined();
    expect(stepOf({ act: 'fill', ref: 'e1', value: 'a@b.c' })).toEqual({
      kind: 'fill',
      target: { ref: 'e1' },
      text: 'a@b.c',
    });
    expect(stepOf({ act: 'done', detail: '' })).toBeUndefined();
  });

  const run = (answers: readonly string[], pages: readonly Stepped[]) => {
    const taken: Step[] = [];
    let asked = 0;
    let shown = 0;
    const subgoal = claudeSubgoal({
      step: async (action) => {
        taken.push(action);
        const next = pages[Math.min(shown, pages.length - 1)] ?? page('');
        shown += 1;
        return next;
      },
      ask: async () => answers[asked++] ?? '',
    });
    return { subgoal, taken };
  };

  test('steps until the model says done', async () => {
    const { subgoal, taken } = run(
      [
        '{"act":"fill","ref":"e1","value":"a@b.c"}',
        '{"act":"done","detail":"filled"}',
      ],
      [page('https://a.test/'), page('https://a.test/next')]
    );
    const result = await subgoal({ goal: 'Fill the email' });
    expect(result).toMatchObject({
      status: 'done',
      reason: 'done',
      detail: 'filled',
    });
    expect(result.page.url).toBe('https://a.test/next');
    expect(taken.map((step) => step.kind)).toEqual(['snapshot', 'fill']);
  });

  test('hands back a password field instead of typing into it', async () => {
    const { subgoal, taken } = run(
      ['{"act":"fill","ref":"e2","value":"hunter2"}'],
      [page('https://a.test/')]
    );
    expect((await subgoal({ goal: 'Sign in' })).reason).toBe('secret_field');
    expect(taken.map((step) => step.kind)).toEqual(['snapshot']);
  });

  test('gives up when nothing changes, and at the step limit', async () => {
    const still = run(Array(5).fill('{"act":"click","ref":"e3"}'), [
      page('https://a.test/'),
    ]);
    expect((await still.subgoal({ goal: 'x' })).reason).toBe('no_progress');
    const moving = run(
      Array(5).fill('{"act":"click","ref":"e3"}'),
      [1, 2, 3, 4, 5, 6].map((n) => page(`https://a.test/${n}`))
    );
    expect((await moving.subgoal({ goal: 'x', maxSteps: 2 })).reason).toBe(
      'step_limit'
    );
  });

  test('hands back when the model gives no usable answer, or the page has a dialog', async () => {
    expect(
      (await run(['?', '?'], [page('https://a.test/')]).subgoal({ goal: 'x' }))
        .reason
    ).toBe('unanswered');
    const dialog = {
      ...page('https://a.test/'),
      dialog: { type: 'confirm', message: 'Leave?', defaultValue: '' },
    };
    expect((await run([], [dialog]).subgoal({ goal: 'x' })).reason).toBe(
      'dialog'
    );
  });
});

describe('the real kit', () => {
  const mail = (
    messages: readonly { id: string; from: string; at: string; text: string }[]
  ): Mailbox => ({
    info: async () => ({ address: 'ada@agents.test', notice: undefined }),
    list: async () => ({
      messages: messages.map(({ id, from }) => ({
        id,
        direction: 'inbound',
        untrusted: { from, to: [], cc: [], subject: 'Code' },
      })),
      nextCursor: undefined,
    }),
    read: async (id) => {
      const found = messages.find((message) => message.id === id);
      if (found === undefined) throw new Error('no such message');
      return {
        id,
        direction: 'inbound',
        threadId: undefined,
        at: found.at,
        untrusted: {
          from: found.from,
          to: [],
          cc: [],
          subject: 'Code',
          text: found.text,
        },
      };
    },
    send: async () => ({ id: 'sent' }),
    reply: async () => ({ id: 'sent' }),
  });

  const kit = (mailbox: Mailbox, slept: number[] = []) =>
    realKit({
      step: async () => page('https://a.test/'),
      subgoal: async () => {
        throw new Error('not here');
      },
      captcha: async () => true,
      ask: async () => '{"ref":"e2"}',
      vault: {
        copy: async () => undefined,
        find: async () => undefined,
        newLogin: async () => ({
          teamId: 't',
          itemId: 'i',
          name: 'n',
          kind: 'login',
        }),
      },
      mailbox,
      clock: {
        now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
        sleep: async (ms) => {
          slept.push(ms);
        },
      },
    });

  test('reads only mail since the time asked, from the sender asked', async () => {
    const s = kit(
      mail([
        {
          id: 'old',
          from: 'Linear <no-reply@linear.test>',
          at: '2026-12-01T11:00:00Z',
          text: 'Your code is 111111',
        },
        {
          id: 'other',
          from: 'GitHub',
          at: '2026-12-01T12:01:00Z',
          text: 'Your code is 222222',
        },
        {
          id: 'new',
          from: 'Linear <no-reply@linear.test>',
          at: '2026-12-01T12:02:00Z',
          text: 'Your code is 333333',
        },
      ])
    );
    expect(
      await s.mailbox.code({ from: 'linear', since: '2026-12-01T12:00:00Z' })
    ).toBe('333333');
    expect(await s.mailbox.address()).toBe('ada@agents.test');
  });

  test('pastes a vault field into the field the model finds, and fails when there is none', async () => {
    const taken: Step[] = [];
    const copied: string[] = [];
    const item = {
      teamId: 't',
      itemId: 'i',
      name: 'Site',
      kind: 'login' as const,
    };
    const make = (answer: string) =>
      realKit({
        step: async (action) => {
          taken.push(action);
          return page('https://a.test/');
        },
        subgoal: async () => {
          throw new Error('not here');
        },
        captcha: async () => true,
        ask: async () => answer,
        vault: {
          copy: async (secret) => {
            copied.push('code' in secret ? 'code' : secret.field);
          },
          find: async () => undefined,
          newLogin: async () => item,
        },
        mailbox: mail([]),
        clock: {
          now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
          sleep: async () => undefined,
        },
      });
    await make('{"ref":"e2"}').paste(
      { item, field: 'password' },
      'the password field'
    );
    expect(copied).toEqual(['password']);
    expect(taken).toEqual([
      { kind: 'snapshot' },
      { kind: 'paste', target: { ref: 'e2' } },
    ]);
    await expect(
      make('{"none":true}').paste(
        { item, field: 'password' },
        'the password field'
      )
    ).rejects.toThrow('nothing on the page fits "the password field"');
  });

  test('looks again a while for mail that has not come', async () => {
    const slept: number[] = [];
    expect(
      await kit(mail([]), slept).mailbox.code({ since: '2026-12-01T12:00:00Z' })
    ).toBeUndefined();
    expect(slept.length).toBe(11);
  });
});
