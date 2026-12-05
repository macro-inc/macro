import { expect, test } from 'bun:test';
import {
  changesOf,
  summaryOf,
  untestedProblems,
  waiverOf,
} from '../test-gates.ts';

const diff = (...lines: string[]) => changesOf(lines.join('\n'));

test('a new file in a capability area is untested unless a test under that area changed too', () => {
  const none = untestedProblems(
    diff('A\tbehavior/capabilities/habits/index.ts'),
    '',
    []
  );
  expect(none).toEqual([
    expect.stringContaining('behavior/capabilities/habits/index.ts is new'),
  ]);
  expect(
    untestedProblems(
      diff(
        'A\tbehavior/capabilities/habits/index.ts',
        'A\tbehavior/capabilities/habits/test/habits.test.ts'
      ),
      '',
      []
    )
  ).toEqual([]);
  // A test in another area doesn't count.
  expect(
    untestedProblems(
      diff(
        'A\tbehavior/capabilities/habits/index.ts',
        'M\tbehavior/capabilities/chat/test/queue.test.ts'
      ),
      '',
      []
    )
  ).toHaveLength(1);
});

test('an agent’s own capability, capabilities/<name>/, is held to the same rule', () => {
  expect(
    untestedProblems(diff('A\tcapabilities/habits/index.ts'), '', [])
  ).toHaveLength(1);
  expect(
    untestedProblems(
      diff(
        'A\tcapabilities/habits/index.ts',
        'A\tcapabilities/habits/test/habits.test.ts'
      ),
      '',
      []
    )
  ).toEqual([]);
});

test('new skills and migrations need tests too; edits, tests and other files do not', () => {
  expect(
    untestedProblems(diff('A\tskills/greet/skill.ts'), '', [])
  ).toHaveLength(1);
  expect(
    untestedProblems(
      diff('A\tskills/greet/skill.ts', 'A\tskills/greet/test/greet.test.ts'),
      '',
      []
    )
  ).toEqual([]);
  expect(
    untestedProblems(diff('A\t.migrations/02/main.ts'), '', [])
  ).toHaveLength(1);
  expect(
    untestedProblems(
      diff(
        'A\t.migrations/02/main.ts',
        'A\t.migrations/02/test/rename/before/a.md'
      ),
      '',
      []
    )
  ).toEqual([]);
  // Another migration's cases don't count.
  expect(
    untestedProblems(
      diff(
        'A\t.migrations/02/main.ts',
        'A\t.migrations/01/test/rename/before/a.md'
      ),
      '',
      []
    )
  ).toHaveLength(1);
  expect(
    untestedProblems(
      diff(
        'M\tbehavior/capabilities/habits/index.ts',
        'A\tAGENT.md',
        'A\tbehavior/capabilities/habits/test/x.test.ts'
      ),
      '',
      [
        'AGENT.md',
        'behavior/capabilities/habits/index.ts',
        'behavior/capabilities/habits/test/x.test.ts',
      ]
    )
  ).toEqual([]);
});

test('a changed capability, skill or migration needs a test beside it in the commit, changed or not', () => {
  const changed = diff('M\tcapabilities/weather/index.ts');
  expect(
    untestedProblems(changed, '', [
      'capabilities/weather/index.ts',
      'capabilities/habits/test/habits.test.ts',
    ])
  ).toEqual([
    'capabilities/weather/index.ts changed and nothing under capabilities/weather/ has a test: add one beside it (test/<name>.test.ts), or say why in a No-Test: trailer on the last commit.',
  ]);
  expect(
    untestedProblems(changed, '', [
      'capabilities/weather/index.ts',
      'capabilities/weather/test/forecast.test.ts',
    ])
  ).toEqual([]);
  expect(
    untestedProblems(diff('M\tskills/greet/skill.ts'), '', [
      'skills/greet/skill.ts',
    ])
  ).toHaveLength(1);
  // A deleted file needs nothing.
  expect(
    untestedProblems(diff('D\tcapabilities/weather/index.ts'), '', [])
  ).toEqual([]);
  expect(
    untestedProblems(changed, 'fix\n\nNo-Test: a typo in a doc comment', [])
  ).toEqual([]);
});

test('a No-Test trailer with a reason waives the rule; one without does not', () => {
  const added = diff('A\tbehavior/capabilities/habits/index.ts');
  expect(waiverOf('feat\n\nNo-Test: re-exports a type')).toBe(
    're-exports a type'
  );
  expect(
    untestedProblems(added, 'feat\n\nNo-Test: re-exports a type', [])
  ).toEqual([]);
  expect(waiverOf('feat\n\nNo-Test:')).toBeUndefined();
  expect(untestedProblems(added, 'feat\n\nNo-Test:', [])).toHaveLength(1);
});

test('the summary of bun test: counts and the names of the failing tests', () => {
  const output = [
    '(pass) fine [0.10ms]',
    '(fail) the index is read again [0.60ms]',
    '(fail) another one',
    '',
    ' 9 pass',
    ' 1 skip',
    ' 2 fail',
    'Ran 12 tests across 1 file. [63.00ms]',
  ].join('\n');
  expect(summaryOf(output)).toEqual({
    pass: 9,
    fail: 2,
    skip: 1,
    failing: ['the index is read again', 'another one'],
  });
  // No summary means the check died before the tests ran.
  expect(summaryOf('error: typecheck failed')).toBeUndefined();
});
