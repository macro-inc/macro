import { expect, test } from 'bun:test';
import { parseSettings } from '../settings.ts';

const file = 'agent.json';
const settings = {
  owner: 'macro|owner@example.com',
  me: 'macro|agent@example.com',
  name: 'Agent',
  email: 'agent@example.com',
  timeZone: 'America/New_York',
  model: 'anthropic/claude-sonnet-5-5',
};

test('a wake reasons at low unless the teammate says otherwise', () => {
  expect(parseSettings(JSON.stringify(settings), file).thinking).toBe('low');
  expect(
    parseSettings(JSON.stringify({ ...settings, thinking: 'high' }), file)
      .thinking
  ).toBe('high');
});

test('a thinking level Pi has no name for is refused', () => {
  expect(() =>
    parseSettings(JSON.stringify({ ...settings, thinking: 'some' }), file)
  ).toThrow('agent.json is not valid');
});
