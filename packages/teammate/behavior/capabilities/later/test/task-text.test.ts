import { expect, test } from 'bun:test';
import { mention, taskBody, taskTitle } from '../task-text.ts';

const sam = 'macro|samfinan@macro.com';

test('a task body names people as mentions, never as raw Macro ids', () => {
  const body = taskBody(
    `Sam Finan (${sam}) asked me on the call whether I should leave calls when I am alone. Tell ${sam} what Wolf says.`
  );
  expect(body).toBe(
    `Sam Finan asked me on the call whether I should leave calls when I am alone. Tell ${mention(sam)} what Wolf says.`
  );
  expect(body).not.toContain(`(${sam})`);
  // Mentions it already holds are kept as they are.
  expect(taskBody(`Ask ${mention(sam)} first`)).toBe(
    `Ask ${mention(sam)} first`
  );
  // A name with its id keeps the name, and names them once more as a mention.
  expect(taskBody(`Ask Sam Finan [${sam}] first`)).toBe(
    `Ask Sam Finan first\n\nPeople: ${mention(sam)}`
  );
});

test('a task title keeps names and drops raw ids', () => {
  expect(taskTitle('Ask Wolf about leaving calls when alone')).toBe(
    'Ask Wolf about leaving calls when alone'
  );
  expect(taskTitle(`Reply to Sam Finan (${sam}) about calls`)).toBe(
    'Reply to Sam Finan about calls'
  );
  expect(taskTitle(`Call ${sam} back`)).toBe('Call back');
});
