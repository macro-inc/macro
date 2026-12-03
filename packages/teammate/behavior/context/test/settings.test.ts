import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { parseSettings, Settings, settingsSection } from '../settings.ts';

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
