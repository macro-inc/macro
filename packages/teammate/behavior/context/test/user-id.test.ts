import { expect, test } from 'bun:test';
import { parseSettings } from '../settings.ts';
import { emailOf, isBotId, parseUserId, userIdOf } from '../user-id.ts';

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

test('a bot is bot| and its uuid; a user whose email starts with bot| is still a user', () => {
  expect(isBotId('bot|0f1e2d3c-0000-7000-8000-000000000001')).toBe(true);
  expect(isBotId('macro|bot|ada@example.com')).toBe(false);
  expect(isBotId('macro|ada@example.com')).toBe(false);
});

test('a user id and its email turn into one another', () => {
  const ada: string = userIdOf('ada@example.com', 'from');
  expect(ada).toBe('macro|ada@example.com');
  expect(emailOf(ada)).toBe('ada@example.com');
  expect(emailOf('macro|bot|ada@example.com')).toBe('bot|ada@example.com');
  expect(emailOf('bot|0f1e2d3c')).toBe('bot|0f1e2d3c');
  expect(() => userIdOf('', 'from')).toThrow(
    'from: must start with "macro|" and name a user'
  );
});
