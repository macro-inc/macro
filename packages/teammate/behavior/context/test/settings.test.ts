import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { passthrough, type Trace } from '../../agent/trace.ts';
import {
  OwnerTimeZoneUnavailable,
  ownerTimeZone,
  ownerTimeZoneFreshMs,
} from '../owner-time-zone.ts';
import { parseSettings, Settings, settingsSection } from '../settings.ts';
import { MacroUserId } from '../user-id.ts';

const file = '/agent/agent.json';
const settings = {
  owner: MacroUserId.parse('macro|owner@example.com'),
  me: MacroUserId.parse('macro|agent@example.com'),
  name: 'Agent',
  email: 'agent@example.com',
};

test('the settings an agent.json names are read as they are', () => {
  expect(parseSettings(JSON.stringify(settings), file)).toEqual({
    settings,
    unknownKeys: [],
  });
});

test('a key the settings do not know is ignored and reported, never a reason not to start', () => {
  const parsed = parseSettings(
    JSON.stringify({
      ...settings,
      mcpCallsPerHour: 20,
      nmae: 'Typo',
      constructor: 1,
    }),
    file
  );

  expect(parsed).toEqual({
    settings,
    unknownKeys: ['mcpCallsPerHour', 'nmae', 'constructor'],
  });
  expect(settingsSection(parsed.unknownKeys)).toContain(
    'mcpCallsPerHour, nmae'
  );
  expect(settingsSection([])).toBe('');
});

test('a wrong value stops the agent, naming the file and the key but never the value', () => {
  const parse = () =>
    parseSettings(JSON.stringify({ ...settings, owner: 'someone' }), file);
  expect(parse).toThrow('/agent/agent.json is not valid');
  expect(parse).toThrow('owner');
  expect(parse).not.toThrow('someone');
});

test('a file that is not JSON is named, and none of its text is quoted', () => {
  const parse = () => parseSettings('{"owner": macro|owner@example.com}', file);
  expect(parse).toThrow('/agent/agent.json is not valid JSON');
  expect(parse).not.toThrow('macro');
});

// The harness seeds a new agent's agent.json from the starter's example, and
// may be newer than the runtime on its computer: an older runtime ignores a
// key it doesn't know, but this one, built from the same tree, knows them all.
test("every key of the starter's agent.example.json is a setting this runtime reads", async () => {
  const example: unknown = await Bun.file(
    join(import.meta.dir, '../../../../starter-agent/agent.example.json')
  ).json();
  const keys =
    typeof example === 'object' && example !== null ? Object.keys(example) : [];

  expect(keys.length).toBeGreaterThan(0);
  expect(keys.filter((key) => !Object.hasOwn(Settings.shape, key))).toEqual([]);
});

// The owner's time zone is no setting: Macro answers it.
const zoneFile = '/agent/state/run/owner-time-zone/zone';

test("the owner's day is the zone the agent's process last learned from Macro, UTC when none or one this runtime can't use", () => {
  const dayFrom = (initial: string | undefined) =>
    ownerTimeZone({
      read: async () => 'Asia/Tokyo',
      initial,
      file: zoneFile,
      disk: { write: async () => undefined },
      now: () => 0,
      trace: passthrough,
    }).day();
  expect(dayFrom('Europe/Paris\n')).toBe('Europe/Paris');
  expect(dayFrom('\n')).toBe('UTC');
  expect(dayFrom(undefined)).toBe('UTC');
  expect(dayFrom('Mars/Olympus\n')).toBe('UTC');
});

test("learning the owner's zone keeps Macro's answer for scripts, and keeps the last one when Macro can't be read", async () => {
  const written: [string, string][] = [];
  const learned = async (
    read: () => Promise<string | undefined>
  ): Promise<string> => {
    const zone = ownerTimeZone({
      read,
      initial: 'Europe/Paris\n',
      file: zoneFile,
      disk: {
        write: async (file, text) => {
          written.push([file, text]);
        },
      },
      now: () => 0,
      trace: passthrough,
    });
    await zone.learn();
    return zone.day();
  };
  expect(await learned(async () => 'America/New_York')).toBe(
    'America/New_York'
  );
  expect(await learned(async () => undefined)).toBe('UTC');
  expect(
    await learned(async () => {
      throw new Error('Macro unreachable');
    })
  ).toBe('Europe/Paris');
  expect(written).toEqual([
    [zoneFile, 'America/New_York\n'],
    [zoneFile, '\n'],
  ]);
});

test("each prompt's owner zone is Macro's answer, read again once it is 5 minutes old, and the last one while Macro can't be read", async () => {
  let clock = 0;
  let answer: string | undefined = 'America/New_York';
  let reads = 0;
  let reachable = true;
  const zone = ownerTimeZone({
    read: async () => {
      reads += 1;
      if (!reachable) throw new Error('Macro unreachable');
      return answer;
    },
    initial: undefined,
    file: zoneFile,
    disk: { write: async () => undefined },
    now: () => clock,
    trace: passthrough,
  });
  expect(await zone.current()).toBe('America/New_York');
  answer = undefined;
  clock = ownerTimeZoneFreshMs - 1;
  expect(await zone.current()).toBe('America/New_York');
  expect(reads).toBe(1);
  clock = ownerTimeZoneFreshMs;
  expect(await zone.current()).toBeUndefined();
  answer = 'Europe/Paris';
  reachable = false;
  clock = 2 * ownerTimeZoneFreshMs;
  expect(await zone.current()).toBeUndefined();
  expect(reads).toBe(3);
});

test("a prompt's owner zone is unavailable, never unknown, when Macro can't be read and has never answered; each read's span says which", async () => {
  const outcomes: (string | number | boolean)[] = [];
  const recording: Trace = (_name, run) =>
    run({
      set: (_attribute, value) => {
        outcomes.push(value);
      },
      traceparent: () => undefined,
    });
  let clock = 0;
  let answer: () => Promise<string | undefined> = async () => {
    throw new Error('HTTP 404');
  };
  const zone = ownerTimeZone({
    read: () => answer(),
    initial: undefined,
    file: zoneFile,
    disk: { write: async () => undefined },
    now: () => clock,
    trace: recording,
  });
  // A missing route (or Macro down) before any answer: unavailable.
  await expect(zone.current()).rejects.toBeInstanceOf(OwnerTimeZoneUnavailable);
  // Macro answers that the owner has none: that alone is unknown.
  answer = async () => undefined;
  expect(await zone.current()).toBeUndefined();
  clock = ownerTimeZoneFreshMs;
  answer = async () => 'America/New_York';
  expect(await zone.current()).toBe('America/New_York');
  // Unreadable again: the last answer Macro gave stays.
  clock = 2 * ownerTimeZoneFreshMs;
  answer = async () => {
    throw new Error('HTTP 503');
  };
  expect(await zone.current()).toBe('America/New_York');
  expect(outcomes).toEqual(['unavailable', 'none', 'known', 'unavailable']);
});

test("the zone this process's start was given serves a prompt while Macro can't be read", async () => {
  const zone = ownerTimeZone({
    read: async () => {
      throw new Error('HTTP 404');
    },
    initial: 'Europe/Paris\n',
    file: zoneFile,
    disk: { write: async () => undefined },
    now: () => 0,
    trace: passthrough,
  });
  expect(await zone.current()).toBe('Europe/Paris');
});

test("a zone from Macro this runtime can't keep time in counts as none: the owner's day is UTC and the span says unknown", async () => {
  const written: [string, string][] = [];
  const outcomes: (string | number | boolean)[] = [];
  const recording: Trace = (_name, run) =>
    run({
      set: (_attribute, value) => {
        outcomes.push(value);
      },
      traceparent: () => undefined,
    });
  let clock = 0;
  const zone = ownerTimeZone({
    read: async () => 'Mars/Olympus',
    initial: 'Europe/Paris\n',
    file: zoneFile,
    disk: {
      write: async (file, text) => {
        written.push([file, text]);
      },
    },
    now: () => clock,
    trace: recording,
  });
  await zone.learn();
  expect(zone.day()).toBe('UTC');
  expect(written).toEqual([[zoneFile, '\n']]);
  clock = ownerTimeZoneFreshMs;
  expect(await zone.current()).toBeUndefined();
  expect(outcomes).toEqual(['unknown']);
});
