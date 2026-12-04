import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import type { AboutPorts } from '../../../capabilities/about/picture.ts';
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
    spentToday: never,
    pausedForCredits: never,
    skills: never,
    voice: async () => 'aura-2-orion-en',
  };
  return { about, asked };
};

const shown = async (about: AboutPorts): Promise<string> => {
  const texts: string[] = [];
  await showAbout(
    {
      wake: { event: { name: 'conversations', payload: {} }, request: '' },
      add: (text: string) => texts.push(text),
    },
    {
      about,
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
  expect(first).toContain('now aura-2-orion-en');
  expect(first).toContain(
    'with `setMySetting` (`mySettings` says what each does). Now: greetOnJoin true, showTyping false, reportUnansweredMail true, typingKeyDelayMs 30.'
  );
  const second = await shown(about);
  expect(second).toContain('working for Olive in the Launch team');
  await shown(about);
  expect(asked).toEqual({ owner: 2, mailbox: 1 });
});

test('a browser that does not answer in time leaves the computer out', async () => {
  const { about } = ports(() => new Promise(() => undefined));
  expect(await shown(about)).not.toContain('your own computer');
}, 5_000);
