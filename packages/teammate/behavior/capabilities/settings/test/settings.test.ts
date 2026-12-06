import { expect, test } from 'bun:test';
import type { MemoryDisk } from '../../../../testing/disk.ts';
import { passthrough, type Trace } from '../../../agent/trace.ts';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import type { Git } from '../../heartbeat/repository.ts';
import type { OwnProfileChange } from '../../profile/context.ts';
import {
  behaviorSettingsPorts,
  checkoutBehaviorSettings,
  tracedBehaviorSettings,
  voiceSettingPorts,
} from '../context.ts';
import { changeSetting, mySettings } from '../index.ts';
import { readBehavior } from '../registry.ts';

const voiceDescription =
  'The voice you speak with on calls: a `model` from `listVoices` (let someone hear a few first with `sendVoiceSamples`). Kept in config/voice.json, which Macro commits for you; your next call speaks with it.';

/** Macro's side of a voice change: the voices it lists, and an update that commits `config/voice.json` to the remote's main (`/remote` on the disk). */
const macroProfile = (disk: MemoryDisk) => {
  const changes: OwnProfileChange[] = [];
  return {
    changes,
    profile: {
      voices: async () => [
        {
          model: 'aura-2-thalia-en',
          name: 'Thalia',
          description: 'American, feminine',
        },
        {
          model: 'aura-2-orion-en',
          name: 'Orion',
          description: 'American, masculine',
        },
      ],
      update: async (change: OwnProfileChange) => {
        changes.push(change);
        if (change.voice !== undefined)
          disk.files.set(
            remoteVoice,
            `${JSON.stringify({ model: change.voice })}\n`
          );
        return { name: 'Ada', role: '' };
      },
    },
  };
};

/** Where the fake remote's main keeps the voice file Macro commits. */
const remoteVoice = '/remote/config/voice.json';

/** Git in the checkout: the remote's main as last fetched is `/remote` on the disk. */
const remoteGit =
  (disk: MemoryDisk): Git =>
  async (args) => {
    const shown = args[0] === 'show' ? args[1]?.split(':')[1] : undefined;
    if (shown === undefined) return { code: 0, stdout: '', stderr: '' };
    const text = disk.files.get(`/remote/${shown}`);
    return text === undefined
      ? {
          code: 128,
          stdout: '',
          stderr: `fatal: path '${shown}' does not exist`,
        }
      : { code: 0, stdout: text, stderr: '' };
  };

/** Every port a settings change reads and writes, on one disk. */
const settingsOn = (disk: MemoryDisk) => ({
  behaviorSettings: behaviorSettingsPorts({ disk, root: '/agent', join }),
  voiceSetting: voiceSettingPorts({
    git: remoteGit(disk),
    disk,
    root: '/agent',
    join,
    trace: passthrough,
  }),
  profile: macroProfile(disk).profile,
  trace: passthrough,
  locked: lockOf(commit),
});

/** The git lock in memory: one change at a time, each committing with `commitWith`. */
const lockOf =
  <Commit>(commitWith: Commit) =>
  <Value>(work: (commit: Commit) => Promise<Value>): Promise<Value> => {
    const run = held.then(() => work(commitWith));
    held = run.then(
      () => undefined,
      () => undefined
    );
    return run;
  };
let held: Promise<void> = Promise.resolve();

/** The commits a change asked for, by subject: git's own commit is tested with git. */
const subjects: string[] = [];
const commit = async (subject: string) => {
  subjects.push(subject);
  return {
    result: 'committed',
    sha: 'c0ffee',
    files: ['config/behavior.json'],
  } as const;
};
const committed = {
  result: 'committed',
  sha: 'c0ffee',
  files: ['config/behavior.json'],
} as const;

test('with no file every setting is its default; a set one is written, read back and confirmed', async () => {
  const disk = memoryDisk();
  const context = settingsOn(disk);

  expect(await mySettings(context)).toEqual({
    settings: [
      {
        key: 'greetOnJoin',
        value: true,
        default: true,
        description:
          'Say "Hi, it\'s <name>." when you join a call you didn\'t place; off, you join and listen.',
      },
      {
        key: 'showTyping',
        value: true,
        default: true,
        description:
          'Show the typing indicator while you compose a chat reply; off, a reply arrives with no indicator first.',
      },
      {
        key: 'reportUnansweredMail',
        value: true,
        default: true,
        description:
          'DM your owner what you made of an email you neither answered nor told them about; off, such mail ends quietly (screened-out mail is always told).',
      },
      {
        key: 'typingKeyDelayMs',
        value: 30,
        default: 30,
        description:
          'Milliseconds between keys when you type into a field key by key in the browser, 0 to 200: lower types faster ("type faster"), higher slower. A code split over one box per character never goes under 40.',
      },
      {
        key: 'voice',
        value: 'aura-2-thalia-en',
        default: 'aura-2-thalia-en',
        description: voiceDescription,
      },
    ],
  });

  expect(
    await changeSetting(context, { key: 'showTyping', value: false })
  ).toEqual({
    key: 'showTyping',
    value: false,
    previous: true,
    commit: committed,
  });
  expect(subjects.at(-1)).toBe('set showTyping to false');
  expect(disk.files.get('/agent/config/behavior.json')).toBe(
    '{\n  "greetOnJoin": true,\n  "showTyping": false,\n  "reportUnansweredMail": true,\n  "typingKeyDelayMs": 30\n}\n'
  );
  expect(
    (await mySettings(context)).settings.find(({ key }) => key === 'showTyping')
      ?.value
  ).toBe(false);
});

test('an unknown key or a value a setting cannot take is refused, and the file is left alone', async () => {
  const disk = memoryDisk({
    '/agent/config/behavior.json': '{ "showTyping": false }\n',
  });
  const context = settingsOn(disk);

  // A script or the shell can pass anything, whatever the types say.
  const unknown = JSON.parse('{ "key": "greetLoudly", "value": false }');
  await expect(changeSetting(context, unknown)).rejects.toThrow(
    'no setting "greetLoudly": the settings are greetOnJoin, showTyping, reportUnansweredMail, typingKeyDelayMs, voice'
  );
  const notBoolean = JSON.parse('{ "key": "greetOnJoin", "value": "no" }');
  await expect(changeSetting(context, notBoolean)).rejects.toThrow(
    'greetOnJoin takes boolean, not "no"'
  );
  const noValue = JSON.parse('{ "key": "greetOnJoin" }');
  await expect(changeSetting(context, noValue)).rejects.toThrow(
    'greetOnJoin takes boolean, not undefined'
  );
  expect(disk.files.get('/agent/config/behavior.json')).toBe(
    '{ "showTyping": false }\n'
  );
});

test('"type faster": the key delay takes a whole number in its bounds, and nothing else', async () => {
  const disk = memoryDisk();
  const context = settingsOn(disk);

  expect(
    await changeSetting(context, { key: 'typingKeyDelayMs', value: 10 })
  ).toEqual({
    key: 'typingKeyDelayMs',
    value: 10,
    previous: 30,
    commit: committed,
  });
  expect(subjects.at(-1)).toBe('set typingKeyDelayMs to 10');
  expect(
    (await behaviorSettingsPorts({ disk, root: '/agent', join }).read())
      .settings.typingKeyDelayMs
  ).toBe(10);

  for (const value of [-1, 201, 12.5, true]) {
    await expect(
      changeSetting(context, { key: 'typingKeyDelayMs', value })
    ).rejects.toThrow(
      `typingKeyDelayMs takes a whole number from 0 to 200, not ${JSON.stringify(value)}`
    );
  }
  await expect(
    changeSetting(context, { key: 'showTyping', value: 0 })
  ).rejects.toThrow('showTyping takes boolean, not 0');
});

test('a key delay out of bounds in the file is its default, and says so', async () => {
  const read = await readBehavior({
    read: async () => '{ "typingKeyDelayMs": 5000, "showTyping": false }',
    root: '/agent',
  });
  expect(read.settings.typingKeyDelayMs).toBe(30);
  expect(read.settings.showTyping).toBe(false);
  expect(read.problem).toContain(
    'typingKeyDelayMs not valid, used the default'
  );
});

test('a change that does not read back is not confirmed', async () => {
  const disk = memoryDisk();
  const context = {
    ...settingsOn(disk),
    behaviorSettings: {
      ...behaviorSettingsPorts({ disk, root: '/agent', join }),
      // A write that never lands.
      write: async () => undefined,
    },
  };
  await expect(
    changeSetting(context, { key: 'greetOnJoin', value: false })
  ).rejects.toThrow('greetOnJoin still reads true');
});

test('a file that is not valid reads as defaults, keeping the values that are, and says why', async () => {
  const read = (files: Readonly<Record<string, string>>) =>
    readBehavior({ read: async (path) => files[path], root: '/agent' });

  expect(
    await read({ '/agent/config/behavior.json': '{ "showTyping": false }' })
  ).toEqual({
    settings: {
      greetOnJoin: true,
      showTyping: false,
      reportUnansweredMail: true,
      typingKeyDelayMs: 30,
    },
  });
  expect(
    await read({
      '/agent/config/behavior.json':
        '{ "showTyping": false, "greetOnJoin": "no" }',
    })
  ).toEqual({
    settings: {
      greetOnJoin: true,
      showTyping: false,
      reportUnansweredMail: true,
      typingKeyDelayMs: 30,
    },
    invalid: ['greetOnJoin'],
    problem: 'config/behavior.json: greetOnJoin not valid, used the default',
  });
  const garbled = await read({ '/agent/config/behavior.json': 'not json' });
  expect(garbled.settings).toEqual({
    greetOnJoin: true,
    showTyping: true,
    reportUnansweredMail: true,
    typingKeyDelayMs: 30,
  });
  expect(garbled.problem).toStartWith('config/behavior.json: SyntaxError');
  expect((await read({ '/agent/config/behavior.json': '[]' })).problem).toBe(
    'config/behavior.json: it is not a JSON object'
  );

  const unreadable = await readBehavior({
    read: async () => {
      throw new Error('EACCES');
    },
    root: '/agent',
  });
  expect(unreadable).toEqual({
    settings: {
      greetOnJoin: true,
      showTyping: true,
      reportUnansweredMail: true,
      typingKeyDelayMs: 30,
    },
    problem: 'config/behavior.json: Error: EACCES',
  });
});

test('a change is committed on its own; a refused one commits nothing', async () => {
  const disk = memoryDisk();
  const asked: string[] = [];
  const context = {
    ...settingsOn(disk),
    locked: lockOf(async (subject: string) => {
      asked.push(subject);
      return { result: 'failed', reason: 'index.lock exists' } as const;
    }),
  };
  // A commit that failed is said, not thrown: the value is in force.
  expect(
    await changeSetting(context, { key: 'greetOnJoin', value: false })
  ).toMatchObject({ value: false, commit: { result: 'failed' } });
  await expect(
    changeSetting(context, { key: 'greetOnJoin', value: 'no' as never })
  ).rejects.toThrow('greetOnJoin takes boolean');
  expect(asked).toEqual(['set greetOnJoin to false']);
});

test('voice is a setting: set through Macro as setVoice sets it, confirmed, and never written to behavior.json', async () => {
  const disk = memoryDisk({
    [remoteVoice]: '{ "model": "aura-2-thalia-en" }\n',
  });
  const macro = macroProfile(disk);
  const asked: string[] = [];
  const context = {
    ...settingsOn(disk),
    profile: macro.profile,
    locked: lockOf(async (subject: string) => {
      asked.push(subject);
      return committed;
    }),
  };

  expect(
    await changeSetting(context, { key: 'voice', value: ' aura-2-orion-en ' })
  ).toEqual({
    key: 'voice',
    value: 'aura-2-orion-en',
    previous: 'aura-2-thalia-en',
  });
  expect(macro.changes).toEqual([{ voice: 'aura-2-orion-en' }]);
  // Macro commits config/voice.json; nothing of the agent's own is committed.
  expect(asked).toEqual([]);
  expect(disk.files.has('/agent/config/behavior.json')).toBe(false);
  expect(
    (await mySettings(context)).settings.find(({ key }) => key === 'voice')
  ).toEqual({
    key: 'voice',
    value: 'aura-2-orion-en',
    default: 'aura-2-thalia-en',
    description: voiceDescription,
  });
});

test('a voice that is not listed, or not a model, is refused before Macro is asked', async () => {
  const disk = memoryDisk();
  const macro = macroProfile(disk);
  const context = { ...settingsOn(disk), profile: macro.profile };

  await expect(
    changeSetting(context, { key: 'voice', value: 'aura-2-zeus-en' })
  ).rejects.toThrow(
    "voice: aura-2-zeus-en isn't one of your voices; pick a model from listVoices"
  );
  await expect(
    changeSetting(context, { key: 'voice', value: 'thalia' })
  ).rejects.toThrow();
  await expect(
    changeSetting(context, { key: 'voice', value: true })
  ).rejects.toThrow('voice takes a model from listVoices, not true');
  expect(macro.changes).toEqual([]);
  expect(disk.files.size).toBe(0);
});

test('a voice file that is not a voice is said, and the voice can still be set', async () => {
  const disk = memoryDisk({ [remoteVoice]: 'not json' });
  const context = settingsOn(disk);

  const read = await mySettings(context);
  expect(read.problem).toStartWith('config/voice.json: SyntaxError');
  expect(read.problem).toEndWith('calls fail until you set the voice');
  expect(
    await changeSetting(context, { key: 'voice', value: 'aura-2-orion-en' })
  ).toEqual({ key: 'voice', value: 'aura-2-orion-en', previous: undefined });
  expect((await mySettings(context)).problem).toBeUndefined();
});

test('two changes at once both hold: each reads the file under the lock the other wrote under', async () => {
  const disk = memoryDisk();
  const context = settingsOn(disk);
  await Promise.all([
    changeSetting(context, { key: 'showTyping', value: false }),
    changeSetting(context, { key: 'greetOnJoin', value: false }),
  ]);
  expect((await mySettings(context)).settings).toMatchObject([
    { key: 'greetOnJoin', value: false },
    { key: 'showTyping', value: false },
    { key: 'reportUnansweredMail', value: true },
    { key: 'typingKeyDelayMs', value: 30 },
    { key: 'voice' },
  ]);
});

test('a lock that stays busy changes nothing', async () => {
  const disk = memoryDisk();
  const context = {
    ...settingsOn(disk),
    locked: async () => {
      throw new Error('the git lock stayed busy');
    },
  };
  await expect(
    changeSetting(context, { key: 'showTyping', value: false })
  ).rejects.toThrow('the git lock stayed busy');
  expect(disk.files.has('/agent/config/behavior.json')).toBe(false);
});

test("the voice is the one Macro committed to the remote's main as last fetched, before the checkout has pulled it", async () => {
  const disk = memoryDisk({
    '/agent/config/voice.json': '{ "model": "aura-2-thalia-en" }\n',
    [remoteVoice]: '{ "model": "aura-2-orion-en" }\n',
  });
  expect(
    (await mySettings(settingsOn(disk))).settings.find(
      ({ key }) => key === 'voice'
    )?.value
  ).toBe('aura-2-orion-en');
});

test("a remote's main never fetched reads the checkout's voice, and says so", async () => {
  const disk = memoryDisk({
    '/agent/config/voice.json': '{ "model": "aura-2-orion-en" }\n',
  });
  const unfetched: Git = async () => ({
    code: 128,
    stdout: '',
    stderr: 'fatal: invalid object name',
  });
  const read = await mySettings({
    ...settingsOn(disk),
    voiceSetting: voiceSettingPorts({
      git: unfetched,
      disk,
      root: '/agent',
      join,
      trace: passthrough,
    }),
  });
  expect(read.settings.find(({ key }) => key === 'voice')?.value).toBe(
    'aura-2-orion-en'
  );
  expect(read.problem).toBe(
    "config/voice.json: refs/remotes/origin/main hasn't been fetched, read the checkout's copy, which a voice change reaches only at the next pull"
  );
});

test('a value that is not valid is recorded on the read span of whoever reads the settings', async () => {
  const spans: {
    name: string;
    attributes: Record<string, string | number | boolean>;
    failed?: string;
  }[] = [];
  const trace: Trace = (name, run) => {
    const span: (typeof spans)[number] = { name, attributes: {} };
    spans.push(span);
    return run({
      set: (key, value) => {
        span.attributes[key] = value;
      },
      traceparent: () => undefined,
      fail: (category) => {
        span.failed = category;
      },
    });
  };
  const settingsIn = (text: string) =>
    tracedBehaviorSettings(
      behaviorSettingsPorts({
        disk: memoryDisk({ '/agent/config/behavior.json': text }),
        root: '/agent',
        join,
      }),
      trace
    );

  expect(
    (await settingsIn('{ "showTyping": "off", "typingKeyDelayMs": -1 }').read())
      .settings
  ).toMatchObject({ showTyping: true, typingKeyDelayMs: 30 });
  await settingsIn('{ "showTyping": false }').read();
  expect(spans).toEqual([
    {
      name: 'agent.settings.behavior_read',
      attributes: {
        'agent.settings.problem': true,
        'agent.settings.invalid': 'showTyping,typingKeyDelayMs',
      },
      failed: 'settings_invalid',
    },
    {
      name: 'agent.settings.behavior_read',
      attributes: { 'agent.settings.problem': false },
    },
  ]);
});

test("the checkout's settings, which the browser reads for its key delay, are read on the settings span", async () => {
  const spans: string[] = [];
  const trace: Trace = (name, run, parent) => {
    spans.push(name);
    return passthrough(name, run, parent);
  };
  const settings = checkoutBehaviorSettings({
    disk: memoryDisk({
      '/agent/config/behavior.json': '{ "typingKeyDelayMs": -1 }',
    }),
    config: { root: '/agent' },
    join,
    trace,
  });

  expect((await settings.read()).settings.typingKeyDelayMs).toBe(30);
  expect(spans).toEqual(['agent.settings.behavior_read']);
});
