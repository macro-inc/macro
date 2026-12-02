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
  for (const leftover of [
    { model: 'anthropic/claude-opus-5-5' },
    { thinking: 'low' },
  ]) {
    const parse = () =>
      parseSettings(JSON.stringify({ ...settings, ...leftover }), file);
    expect(parse).toThrow('/agent/agent.json is not valid');
    expect(parse).toThrow(Object.keys(leftover)[0]);
  }
});
