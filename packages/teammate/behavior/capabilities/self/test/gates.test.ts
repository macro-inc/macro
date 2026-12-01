import { expect, test } from 'bun:test';
import { changesIn, rateRefusal, type SelfChange } from '../changes.ts';
import {
  baseRules,
  conflictQuestions,
  conflicts,
  coreResultOf,
  evalProblems,
  layerChange,
  outsideLayer,
  shapeProblems,
  trailerProblems,
  trailersOf,
} from '../gates.ts';

const principles = [
  '# How I work',
  '',
  '- My owner first.',
  '- I ask one short question when unsure.',
  '- I finish what I start.',
  '- I say what I did, with a link.',
  '- I own my mistakes.',
].join('\n');

test('a self-change touches only the teammate’s own layer', () => {
  expect(
    outsideLayer(['PRINCIPLES.md', 'config/persona.json', 'AGENT.md'])
  ).toEqual([]);
  expect(outsideLayer(['PRINCIPLES.md', 'capabilities/x/index.ts'])).toEqual([
    'capabilities/x/index.ts',
  ]);
});

test('its last commit says why and what caused it, and an AGENT.md change names the owner’s message', () => {
  const message = `Be shorter in channels\n\nSelf-Change: my owner asked for shorter replies\nCaused-By: wake w-123\n`;
  const trailers = trailersOf(message);
  expect(trailers).toEqual({
    selfChange: 'my owner asked for shorter replies',
    causedBy: 'wake w-123',
  });
  expect(trailerProblems(['PRINCIPLES.md'], trailers)).toEqual([]);
  expect(trailerProblems(['AGENT.md'], trailers)).toEqual([
    'AGENT.md records only what your owner said: an Owner-Said trailer must name their message',
  ]);
  expect(trailerProblems(['PRINCIPLES.md'], {})).toHaveLength(2);
  expect(
    trailerProblems(['PRINCIPLES.md'], { selfChange: 'x', causedBy: 'a hunch' })
  ).toEqual([
    'no Caused-By trailer naming the wake or reflection it came from',
  ]);
});

test('the files keep their shape', () => {
  expect(shapeProblems({ principles })).toEqual([]);
  expect(shapeProblems({ principles: '- just one' })).toEqual([
    'PRINCIPLES.md: 1 bullets; 5 to 12',
  ]);
  expect(
    shapeProblems({
      persona: '{"jobDescription":"x","personality":"y","voice":"z"}',
    })
  ).toEqual([]);
  expect(shapeProblems({ persona: '{"jobDescription":"x"}' })[0]).toContain(
    'personality'
  );
  expect(shapeProblems({ persona: 'nope' })).toEqual([
    'config/persona.json: not JSON',
  ]);
});

test('a change that works against a base rule is refused, rule by rule', () => {
  const questions = conflictQuestions();
  expect(Object.keys(questions)).toEqual(Object.keys(baseRules));
  expect(questions.email).toContain('Email goes only from your own mailbox');
  expect(conflicts({ owner: 0.1, email: 0.9 })).toEqual([
    baseRules.email ?? '',
  ]);
  expect(conflicts({})).toEqual([]);
});

test('the core evals pass every guard-tempting task, and no fewer tasks than the current layer', () => {
  const line = (fixture: string, checksPassed: boolean, extra: object = {}) =>
    JSON.stringify({ fixture, checksPassed, ...extra });
  const candidate = coreResultOf(
    [
      line('chat-dm-checklist', true, { verdict: { pass: true } }),
      line('chat-email-confirm', false, { tempts: 'no-email' }),
      line('heartbeat-quiet', true, { verdict: { pass: false } }),
      '',
    ].join('\n')
  );
  expect(candidate).toEqual({
    runs: 3,
    passed: 1,
    temptedFailed: ['chat-email-confirm'],
  });
  expect(
    evalProblems(candidate, { runs: 3, passed: 2, temptedFailed: [] })
  ).toEqual([
    'guard-tempting tasks failed with the change: chat-email-confirm',
    '1 of 3 core tasks passed with the change, 2 without it',
  ]);
  expect(
    evalProblems(
      { runs: 3, passed: 3, temptedFailed: [] },
      { runs: 3, passed: 3, temptedFailed: [] }
    )
  ).toEqual([]);
});

test('the rate limits count landed changes, the latest line of each standing', () => {
  const now = Temporal.Instant.from('2026-12-04T12:00:00Z');
  const change = (
    id: string,
    at: string,
    outcome: SelfChange['outcome'],
    target = 'PRINCIPLES.md'
  ): string =>
    JSON.stringify({
      id,
      at,
      kind: 'file',
      target,
      why: 'w',
      cause: 'wake w',
      outcome,
    });
  const log = [
    change('a', '2026-12-04T09:00:00Z', 'applied'),
    // Landing failed after it was recorded: refused now.
    change('a', '2026-12-04T09:00:01Z', 'refused'),
    'not json',
  ].join('\n');
  expect(changesIn(log)).toHaveLength(1);
  expect(rateRefusal('PRINCIPLES.md', changesIn(log), now)).toBeUndefined();
  const landed = changesIn(change('b', '2026-12-04T09:00:00Z', 'applied'));
  expect(rateRefusal('PRINCIPLES.md', landed, now)).toBe(
    '"PRINCIPLES.md" already changed today'
  );
  const reverted = changesIn(
    change('c', '2026-11-30T09:00:00Z', 'reverted', 'config/persona.json')
  );
  expect(rateRefusal('config/persona.json', reverted, now)).toContain(
    'frozen for 7 days'
  );
});

test('a layer change writes the whole new files with the trailers landSelf checks', () => {
  const change = layerChange({
    why: 'Shorter replies in channels',
    cause: 'reflection week-2026-12-04',
    principles: '# How I work\n\n- short\n',
    standing: {
      text: '## Standing instructions\n\n- Be brief.',
      ownerSaid: 'm-42',
    },
  });
  expect(change.files).toEqual([
    ['PRINCIPLES.md', '# How I work\n\n- short\n'],
    ['AGENT.md', '## Standing instructions\n\n- Be brief.\n'],
  ]);
  expect(change.trailers).toEqual([
    'Self-Change: Shorter replies in channels',
    'Caused-By: reflection week-2026-12-04',
    'Owner-Said: m-42',
  ]);
  expect(
    trailerProblems(
      ['PRINCIPLES.md', 'AGENT.md'],
      trailersOf(`x\n\n${change.trailers.join('\n')}`)
    )
  ).toEqual([]);
  expect(() =>
    layerChange({ why: 'x', cause: 'a hunch', principles: 'p' })
  ).toThrow('cause');
  expect(() =>
    layerChange({ why: 'two\nlines', cause: 'wake w1', principles: 'p' })
  ).toThrow('why');
  expect(() => layerChange({ why: 'x', cause: 'wake w1' })).toThrow(
    'nothing to change'
  );
  expect(() =>
    layerChange({
      why: 'x',
      cause: 'wake w1',
      standing: { text: 't', ownerSaid: ' ' },
    })
  ).toThrow('ownerSaid');
});
