import { expect, test } from 'bun:test';
import { parseSettings } from '../settings.ts';
import { parseUserId } from '../user-id.ts';

test('a Macro user id is macro| and the user after it, as the SDK reads one', () => {
  const ada: string = parseUserId('macro|ada@example.com', 'userId');
  expect(ada).toBe('macro|ada@example.com');
  const bot: string = parseUserId('macro|bot|ada@example.com', 'userId');
  expect(bot).toBe('macro|bot|ada@example.com');
  for (const text of [
    'ada@example.com',
    'macro|',
    'bot|0f1e2d3c',
    'macro|ada @example.com',
  ])
    expect(() => parseUserId(text, 'userId')).toThrow(
      'userId: must start with "macro|" and name a user'
    );
});

test("agent.json's owner and me are Macro user ids", () => {
  const agent = {
    owner: 'macro|',
    me: 'macro|agent@example.com',
    name: 'Agent',
    email: 'agent@example.com',
    timeZone: 'UTC',
  };
  expect(() =>
    parseSettings(JSON.stringify(agent), '/agent/agent.json')
  ).toThrow('/agent/agent.json is not valid');
  expect(() =>
    parseSettings(JSON.stringify(agent), '/agent/agent.json')
  ).toThrow('name a user');
});
