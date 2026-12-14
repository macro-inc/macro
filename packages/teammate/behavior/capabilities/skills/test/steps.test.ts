import { describe, expect, test } from 'bun:test';
import {
  nothingPasted,
  type Step,
  type Stepped,
} from '../../browser/browse.ts';
import type { Mailbox } from '../../mailbox/macro.ts';
import { codeIn, linkIn, locatedRef, realKit } from '../steps.ts';
import { claudeSubgoal, parseChoice, refused, stepOf } from '../subgoal.ts';
import { unusedSelf } from './fakes.ts';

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
    expect(codeIn('Your code: AB12CD\nCopyright 2026')).toBe('AB12CD');
    expect(codeIn('Use 482913 to finish signing up')).toBe('482913');
    expect(codeIn('Hello there')).toBeUndefined();
  });

  test('finds the confirmation link, never a footer link', () => {
    expect(
      linkIn('See https://site.test/pricing or https://site.test/confirm?t=1.')
    ).toBe('https://site.test/confirm?t=1');
    expect(
      linkIn('Your code is 482913. https://site.test/about')
    ).toBeUndefined();
    expect(linkIn('no links')).toBeUndefined();
  });
});

describe('locating a field', () => {
  test('takes only a ref that is on the page, including frame-prefixed Playwright refs', () => {
    expect(locatedRef('{"ref":"e2"}', snapshot)).toBe('e2');
    expect(locatedRef('Sure: {"ref":"e9"}', snapshot)).toBeUndefined();
    expect(locatedRef('{"none":true}', snapshot)).toBeUndefined();
    expect(locatedRef('nonsense', snapshot)).toBeUndefined();
    const framed = [
      '- textbox "Email" [ref=f16e36]',
      '- textbox "Password" [ref=f16e41]',
      '- button "Continue" [ref=f26e92]',
    ].join('\n');
    expect(locatedRef('{"ref":"f16e41"}', framed)).toBe('f16e41');
    expect(
      locatedRef('{"ref":"f1f2e3"}', '- textbox "Code" [ref=f1f2e3]')
    ).toBe('f1f2e3');
  });
});

describe('a subgoal on the Claude path', () => {
  test('parses one choice (including frame-prefixed refs), and refuses refs not on the page and typing into a password field', () => {
    expect(parseChoice('{"act":"click","ref":"e3"}')).toEqual({
      act: 'click',
      ref: 'e3',
    });
    expect(parseChoice('{"act":"click","ref":"f16e36"}')).toEqual({
      act: 'click',
      ref: 'f16e36',
    });
    expect(parseChoice('{"act":"fill","ref":"f26e92","value":"Ada"}')).toEqual({
      act: 'fill',
      ref: 'f26e92',
      value: 'Ada',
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
        injectionRisk: 'none',
        untrusted: {
          from: found.from,
          to: [],
          cc: [],
          subject: 'Code',
          text: found.text,
        },
      };
    },
    send: async () => ({ status: 'sent', id: 'sent' }),
    reply: async () => ({ status: 'sent', id: 'sent' }),
    cancelQueued: async () => 'cancelled',
    expect: async () => {},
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
        usable: async () => true,
        newLogin: async () => ({
          teamId: 't',
          itemId: 'i',
          name: 'n',
          kind: 'login',
        }),
      },
      mailbox,
      self: unusedSelf,
      clock: {
        now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
        sleep: async (ms) => {
          slept.push(ms);
        },
      },
    });

  test('reads only mail since the time asked, from the sender asked', async () => {
    const s = kit(
      // Newest first, as the mailbox lists it.
      mail([
        {
          id: 'new',
          from: 'Linear <no-reply@linear.test>',
          at: '2026-12-01T12:02:00Z',
          text: 'Your code is 333333',
        },
        {
          id: 'other',
          from: 'GitHub',
          at: '2026-12-01T12:01:00Z',
          text: 'Your code is 222222',
        },
        {
          id: 'old',
          from: 'Linear <no-reply@linear.test>',
          at: '2026-12-01T11:00:00Z',
          text: 'Your code is 111111',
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
          usable: async () => true,
          newLogin: async () => item,
        },
        mailbox: mail([]),
        self: unusedSelf,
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
    // Found on one snapshot, checked on a second, then pasted.
    expect(taken).toEqual([
      { kind: 'snapshot' },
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

  test('uses fillSecret directly when provided instead of copying to the clipboard', async () => {
    const taken: Step[] = [];
    const filled: unknown[] = [];
    let copied = 0;
    const item = {
      teamId: 't',
      itemId: 'i',
      name: 'Site',
      kind: 'login' as const,
    };
    const s = realKit({
      step: async (action) => {
        taken.push(action);
        return page('https://a.test/');
      },
      fillSecret: async (input) => {
        filled.push(input);
        return page('https://a.test/');
      },
      subgoal: async () => {
        throw new Error('not here');
      },
      captcha: async () => true,
      ask: async () => '{"ref":"e2"}',
      vault: {
        copy: async () => {
          copied += 1;
        },
        usable: async () => true,
        newLogin: async () => item,
      },
      mailbox: mail([]),
      self: unusedSelf,
      clock: {
        now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
        sleep: async () => undefined,
      },
    });
    await s.paste({ item, field: 'password' }, 'the password field');
    await s.paste({ item, code: true }, 'the 2FA field');
    expect(copied).toBe(0);
    expect(filled).toEqual([
      { target: { ref: 'e2' }, item, field: 'password' },
      { target: { ref: 'e2' }, item, code: true },
    ]);
    expect(taken.every((action) => action.kind === 'snapshot')).toBe(true);
  });

  test('copies once more when a paste pasted nothing, and stops after the second', async () => {
    const taken: Step[] = [];
    let copies = 0;
    const item = {
      teamId: 't',
      itemId: 'i',
      name: 'Site',
      kind: 'login' as const,
    };
    const make = (emptyPastes: number) => {
      let left = emptyPastes;
      return realKit({
        step: async (action) => {
          taken.push(action);
          if (action.kind === 'paste' && left > 0) {
            left -= 1;
            throw new Error(nothingPasted);
          }
          return page('https://a.test/');
        },
        subgoal: async () => {
          throw new Error('not here');
        },
        captcha: async () => true,
        ask: async () => '{"ref":"e2"}',
        vault: {
          copy: async () => {
            copies += 1;
          },
          usable: async () => true,
          newLogin: async () => item,
        },
        mailbox: mail([]),
        self: unusedSelf,
        clock: {
          now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
          sleep: async () => undefined,
        },
      });
    };
    await make(1).paste({ item, field: 'password' }, 'the password field');
    expect(copies).toBe(2);
    expect(taken.filter((action) => action.kind === 'paste')).toHaveLength(2);
    copies = 0;
    await expect(
      make(2).paste({ item, field: 'password' }, 'the password field')
    ).rejects.toThrow(nothingPasted);
    expect(copies).toBe(2);
  });

  test('looks again a while for mail that has not come', async () => {
    const slept: number[] = [];
    expect(
      await kit(mail([]), slept).mailbox.code({ since: '2026-12-01T12:00:00Z' })
    ).toBeUndefined();
    expect(slept.length).toBe(11);
  });
});

describe('the fixes a review asked for', () => {
  const item = {
    teamId: 't',
    itemId: 'i',
    name: 'Site',
    kind: 'login' as const,
  };
  const ports = (step: (action: Step) => Promise<Stepped>, mailbox: Mailbox) =>
    realKit({
      step,
      subgoal: async () => {
        throw new Error('not here');
      },
      captcha: async () => true,
      ask: async () => '{"ref":"e2"}',
      vault: {
        copy: async () => undefined,
        usable: async () => true,
        newLogin: async () => item,
      },
      mailbox,
      self: unusedSelf,
      clock: {
        now: () => Temporal.Instant.from('2026-12-01T12:00:00Z'),
        sleep: async () => undefined,
      },
    });
  const none: Mailbox = {
    info: async () => ({ address: 'a@agents.test', notice: undefined }),
    list: async () => ({ messages: [], nextCursor: undefined }),
    read: async () => {
      throw new Error('none');
    },
    send: async () => ({ status: 'sent', id: 's' }),
    reply: async () => ({ status: 'sent', id: 's' }),
    cancelQueued: async () => 'cancelled',
    expect: async () => {},
  };

  test('never pastes into a ref once the page has moved', async () => {
    const taken: Step[] = [];
    const pages = [page('https://a.test/'), page('https://a.test/other')];
    const s = ports(async (action) => {
      taken.push(action);
      return pages.shift() ?? page('https://a.test/other');
    }, none);
    await expect(
      s.paste({ item, field: 'password' }, 'the password field')
    ).rejects.toThrow('the page changed before the field could be filled');
    expect(taken.map((step) => step.kind)).toEqual(['snapshot', 'snapshot']);
  });

  test('pages back through the mailbox until mail is older than asked', async () => {
    const message = (id: string, at: string, text: string) => ({
      id,
      at,
      text,
    });
    const first = Array.from({ length: 20 }, (_, n) =>
      message(`new-${n}`, '2026-12-01T12:05:00Z', 'Newsletter')
    );
    const second = [
      message('code', '2026-12-01T12:01:00Z', 'Your code is 777777'),
      message('old', '2026-12-01T11:00:00Z', 'Your code is 111111'),
    ];
    const all = [...first, ...second];
    const listed: (string | undefined)[] = [];
    const mailbox: Mailbox = {
      ...none,
      list: async ({ cursor }) => {
        listed.push(cursor);
        const batch = cursor === undefined ? first : second;
        return {
          messages: batch.map(({ id }) => ({
            id,
            direction: 'inbound',
            untrusted: { from: 'Site', to: [], cc: [], subject: 'Hi' },
          })),
          nextCursor: cursor === undefined ? 'page-2' : undefined,
        };
      },
      read: async (id) => {
        const found = all.find((one) => one.id === id);
        if (found === undefined) throw new Error('no such message');
        return {
          id,
          direction: 'inbound',
          threadId: undefined,
          at: found.at,
          injectionRisk: 'none',
          untrusted: {
            from: 'Site',
            to: [],
            cc: [],
            subject: 'Hi',
            text: found.text,
          },
        };
      },
    };
    const s = ports(async () => page('https://a.test/'), mailbox);
    expect(await s.mailbox.code({ since: '2026-12-01T12:00:00Z' })).toBe(
      '777777'
    );
    expect(listed).toEqual([undefined, 'page-2']);
  });

  test('presses only named keys, and decides again from a fresh page after a failed step', async () => {
    expect(refused({ act: 'press', key: 'a' }, snapshot)?.reason).toBe(
      'unsure'
    );
    expect(refused({ act: 'press', key: 'Enter' }, snapshot)).toBeUndefined();
    expect(
      refused({ act: 'press', key: 'Shift+Tab' }, snapshot)
    ).toBeUndefined();
    const taken: Step[] = [];
    let failedOnce = false;
    const answers = [
      '{"act":"click","ref":"e3"}',
      '{"act":"done","detail":"there"}',
    ];
    const subgoal = claudeSubgoal({
      step: async (action) => {
        taken.push(action);
        if (action.kind === 'click' && !failedOnce) {
          failedOnce = true;
          throw new Error('the page went away');
        }
        return page(
          taken.length > 2 ? 'https://a.test/after' : 'https://a.test/'
        );
      },
      ask: async () => answers.shift() ?? '',
    });
    const result = await subgoal({ goal: 'Continue' });
    expect(taken.map((step) => step.kind)).toEqual([
      'snapshot',
      'click',
      'snapshot',
    ]);
    expect(result).toMatchObject({ status: 'done' });
    expect(result.page.url).toBe('https://a.test/after');
  });
});
