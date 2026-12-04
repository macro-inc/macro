import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import type { AboutPorts } from '../../../capabilities/about/picture.ts';
import type { MeteredSpend } from '../../../capabilities/about/usage.ts';
import { showAbout } from '../about.ts';

const never = async (): Promise<never> => {
  throw new Error('not asked in the section');
};

/** Ports that count how often the owner's name and the mailbox are asked. */
const ports = (browser: () => Promise<boolean>) => {
  const asked = { owner: 0, mailbox: 0 };
  const about: AboutPorts = {
    ownerName: async () => {
      asked.owner += 1;
      if (asked.owner === 1) throw new Error('Macro is down');
      return 'Olive';
    },
    teamName: async () => 'Launch',
    identityWritten: never,
    browserReady: browser,
    screen: never,
    mailbox: async () => {
      asked.mailbox += 1;
      return { address: 'ada@mail.example', notice: undefined };
    },
    tasks: never,
    schedules: never,
    apps: never,
    vault: never,
    spentToday: async () => 1.5,
    pausedForCredits: never,
    skills: never,
    ownCapabilities: never,
    voice: async () => 'aura-2-orion-en',
  };
  return { about, asked };
};

const shown = async (
  about: AboutPorts,
  metered: MeteredSpend | undefined = undefined
): Promise<string> => {
  const texts: string[] = [];
  await showAbout(
    {
      wake: { event: { name: 'conversations', payload: {} }, request: '' },
      add: (text: string) => texts.push(text),
    },
    {
      about,
      usage: { meteredGlance: () => metered },
      behaviorSettings: {
        read: async () => ({
          settings: {
            greetOnJoin: true,
            showTyping: false,
            reportUnansweredMail: true,
            typingKeyDelayMs: 30,
          },
        }),
      },
      trace: passthrough,
      config: { identity: { name: 'Ada' } },
    }
  );
  return texts.join('\n');
};

test('each wake says what the agent is; a name that answered is kept, one that failed is asked again', async () => {
  const { about, asked } = ports(async () => true);
  const first = await shown(about);
  expect(first).toContain('You are Ada, a Macro teammate');
  expect(first).toContain('working for your owner in the Launch team');
  expect(first).toContain('ada@mail.example');
  expect(first).toContain('your own computer');
  expect(first).toContain(
    'Now: greetOnJoin true, showTyping false, reportUnansweredMail true, typingKeyDelayMs 30, voice aura-2-orion-en.'
  );
  expect(first.match(/aura-2-orion-en/g)).toHaveLength(1);
  const second = await shown(about);
  expect(second).toContain('working for Olive in the Launch team');
  await shown(about);
  expect(asked).toEqual({ owner: 2, mailbox: 1 });
});

test('a browser that does not answer in time leaves the computer out', async () => {
  const { about } = ports(() => new Promise(() => undefined));
  expect(await shown(about)).not.toContain('your own computer');
}, 5_000);

test('each wake says what the agent spent where it is known without waiting, and that myUsage has the rest', async () => {
  const { about } = ports(async () => true);
  expect(await shown(about)).toContain(
    '- Know what you cost and have done: you spent $1.50 today; `myUsage` has the detail by period and kind of wake, your budget, credits and jobs.'
  );
  expect(
    await shown(about, {
      todayUsd: 1.9,
      last7DaysUsd: 4.1,
      last30DaysUsd: 42.5,
      countedLast30DaysUsd: 0,
    })
  ).toContain(
    'you spent $1.50 today, $42.50 over the last 30 days; `myUsage` has the detail'
  );
  expect(
    await shown({
      ...about,
      spentToday: async () => {
        throw new Error('disk full');
      },
    })
  ).toContain(
    '- Know what you cost and have done: `myUsage` has your spend by period and kind of wake, your budget, credits and jobs.'
  );
});
