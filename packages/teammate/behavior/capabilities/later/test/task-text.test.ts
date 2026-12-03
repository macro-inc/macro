import { expect, test } from 'bun:test';
import { mention, taskBody, taskTitle } from '../task-text.ts';

const ann = 'macro|ann@example.test';

test('a task body names people as mentions, never as raw Macro ids', () => {
  const body = taskBody(
    `Ann Lee (${ann}) asked me on the call whether I should leave calls when I am alone. Tell ${ann} what Bo says.`
  );
  expect(body).toBe(
    `Ann Lee asked me on the call whether I should leave calls when I am alone. Tell ${mention(ann)} what Bo says.`
  );
  expect(body).not.toContain(`(${ann})`);
  // Mentions it already holds are kept as they are.
  expect(taskBody(`Ask ${mention(ann)} first`)).toBe(
    `Ask ${mention(ann)} first`
  );
  // A name with its id keeps the name, and names them once more as a mention.
  expect(taskBody(`Ask Ann Lee [${ann}] first`)).toBe(
    `Ask Ann Lee first\n\nPeople: ${mention(ann)}`
  );
});

test('a task title keeps names and drops raw ids', () => {
  expect(taskTitle('Ask Bo about leaving calls when alone')).toBe(
    'Ask Bo about leaving calls when alone'
  );
  expect(taskTitle(`Reply to Ann Lee (${ann}) about calls`)).toBe(
    'Reply to Ann Lee about calls'
  );
  expect(taskTitle(`Call ${ann} back`)).toBe('Call back');
});
