import { expect, test } from 'bun:test';
import { passthrough } from '../../../agent/trace.ts';
import { join, memoryDisk } from '../../../context/test/fakes.ts';
import { behaviorSettingsPorts } from '../context.ts';
import { changeSetting, mySettings } from '../index.ts';
import { readBehavior } from '../registry.ts';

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
  const context = {
    behaviorSettings: behaviorSettingsPorts({ disk, root: '/agent', join }),
    trace: passthrough,
    commit,
  };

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
  const context = {
    behaviorSettings: behaviorSettingsPorts({ disk, root: '/agent', join }),
    trace: passthrough,
    commit,
  };

  // A script or the shell can pass anything, whatever the types say.
  const unknown = JSON.parse('{ "key": "greetLoudly", "value": false }');
  await expect(changeSetting(context, unknown)).rejects.toThrow(
    'no setting "greetLoudly": the settings are greetOnJoin, showTyping, reportUnansweredMail, typingKeyDelayMs'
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
  const context = {
    behaviorSettings: behaviorSettingsPorts({ disk, root: '/agent', join }),
    trace: passthrough,
    commit,
  };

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
    behaviorSettings: {
      ...behaviorSettingsPorts({ disk, root: '/agent', join }),
      // A write that never lands.
      write: async () => undefined,
    },
    trace: passthrough,
    commit,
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

test('greetOnJoin set with the old callPreferences is kept until behavior.json sets it, and the first change moves it there', async () => {
  const disk = memoryDisk({
    '/agent/config/calls.json': '{\n  "greetOnJoin": false\n}\n',
  });
  const ports = behaviorSettingsPorts({ disk, root: '/agent', join });
  expect((await ports.read()).settings.greetOnJoin).toBe(false);

  await changeSetting(
    { behaviorSettings: ports, trace: passthrough, commit },
    { key: 'reportUnansweredMail', value: false }
  );
  expect(disk.files.get('/agent/config/behavior.json')).toBe(
    '{\n  "greetOnJoin": false,\n  "showTyping": true,\n  "reportUnansweredMail": false,\n  "typingKeyDelayMs": 30\n}\n'
  );

  // behavior.json wins once it says.
  disk.files.set('/agent/config/behavior.json', '{ "greetOnJoin": true }\n');
  expect((await ports.read()).settings.greetOnJoin).toBe(true);
});

test('a change is committed on its own; a refused one commits nothing', async () => {
  const disk = memoryDisk();
  const asked: string[] = [];
  const context = {
    behaviorSettings: behaviorSettingsPorts({ disk, root: '/agent', join }),
    trace: passthrough,
    commit: async (subject: string) => {
      asked.push(subject);
      return { result: 'locked' } as const;
    },
  };
  // A commit that couldn't run is said, not thrown: the value is in force.
  expect(
    await changeSetting(context, { key: 'greetOnJoin', value: false })
  ).toMatchObject({ value: false, commit: { result: 'locked' } });
  await expect(
    changeSetting(context, { key: 'greetOnJoin', value: 'no' as never })
  ).rejects.toThrow('greetOnJoin takes boolean');
  expect(asked).toEqual(['set greetOnJoin to false']);
});
