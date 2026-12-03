import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { roles } from '../../agent/roles.ts';
import { config } from '../config.ts';
import {
  ownerTimeZone,
  ownerTimeZoneIn,
  parseSettings,
  Settings,
  settingsSection,
  withOwnerTimeZone,
} from '../settings.ts';

const file = '/agent/agent.json';
const settings = {
  owner: 'macro|owner@example.com',
  me: 'macro|agent@example.com',
  name: 'Agent',
  email: 'agent@example.com',
  timeZone: 'America/New_York',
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

test('deployed model settings are ignored with one warning listing the keys', () => {
  const warnings: (readonly string[])[] = [];
  const parsed = parseSettings(
    JSON.stringify({ ...settings, model: 'claude-test', thinking: 'low' }),
    file,
    (keys) => warnings.push(keys)
  );
  expect(parsed).toEqual({ settings, unknownKeys: [] });
  expect(warnings).toEqual([['model', 'thinking']]);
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

test("the owner's zone is known only once someone recorded a real one: not missing, not Create's UTC, not a misspelling", () => {
  expect(ownerTimeZone('America/New_York')).toBe('America/New_York');
  expect(ownerTimeZone('Etc/UTC')).toBe('Etc/UTC');
  expect(ownerTimeZone(undefined)).toBeUndefined();
  expect(ownerTimeZone('UTC')).toBeUndefined();
  expect(ownerTimeZone('utc')).toBeUndefined();
  expect(ownerTimeZone('america/new_york')).toBe('America/New_York');
  expect(ownerTimeZone('+05:00')).toBeUndefined();
  expect(ownerTimeZone('America/Atlantis')).toBeUndefined();
  expect(ownerTimeZoneIn(JSON.stringify(settings))).toBe('America/New_York');
  expect(ownerTimeZoneIn('{"timeZone": "UTC"}')).toBeUndefined();
  expect(ownerTimeZoneIn('not json')).toBeUndefined();
  expect(ownerTimeZoneIn(undefined)).toBeUndefined();
});

test("recording the owner's zone keeps every other key, writes UTC as Etc/UTC, and refuses a name that is no zone", () => {
  const before = JSON.stringify({ ...settings, timeZone: 'UTC', jobPool: 3 });
  expect(JSON.parse(withOwnerTimeZone(before, 'Europe/Paris'))).toEqual({
    ...settings,
    timeZone: 'Europe/Paris',
    jobPool: 3,
  });
  expect(JSON.parse(withOwnerTimeZone(before, 'utc')).timeZone).toBe('Etc/UTC');
  expect(JSON.parse(withOwnerTimeZone(before, 'europe/paris')).timeZone).toBe(
    'Europe/Paris'
  );
  expect(() => withOwnerTimeZone(before, '+05:00')).toThrow(
    '+05:00 is not a time zone'
  );
  expect(() => withOwnerTimeZone(before, 'Mars/Olympus')).toThrow(
    'Mars/Olympus is not a time zone'
  );
});

test("the owner's day is the owner's zone once known, and UTC until then", () => {
  const dayOf = (timeZone: string | undefined) =>
    config({
      root: '/agent',
      behavior: '/package/behavior',
      home: '/home/agent',
      join,
      settings: { ...settings, timeZone },
      roles: roles(undefined, 'config/models.json'),
    }).timeZone;
  expect(dayOf('Europe/Paris')).toBe('Europe/Paris');
  expect(dayOf('UTC')).toBe('UTC');
  expect(dayOf(undefined)).toBe('UTC');
  expect(dayOf('Nowhere/Land')).toBe('UTC');
});
