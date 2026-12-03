import { expect, test } from 'bun:test';
import { parseSettings } from '../settings.ts';

const file = '/agent/agent.json';
const settings = {
  owner: 'macro|owner@example.com',
  me: 'macro|agent@example.com',
  name: 'Agent',
  email: 'agent@example.com',
  timeZone: 'America/New_York',
};

test('the settings an agent.json names are read as they are', () => {
  expect(parseSettings(JSON.stringify(settings), file)).toEqual(settings);
});

test('a key the settings do not know stops the agent, naming the file and the key', () => {
  const parse = () =>
    parseSettings(JSON.stringify({ ...settings, unknownKey: 1 }), file);
  expect(parse).toThrow('/agent/agent.json is not valid');
  expect(parse).toThrow('unknownKey');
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
  expect(parsed).toEqual(settings);
  expect(warnings).toEqual([['model', 'thinking']]);
});
