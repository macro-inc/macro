import { expect, test } from 'bun:test';
import type { Listed } from '../../../behavior/capabilities/skills/library.ts';
import { replay } from '../../../behavior/capabilities/skills/replay.ts';
import { developCharacter } from '../skill.ts';

const skills: readonly Listed[] = [
  { source: 'macro', skill: developCharacter },
];
const change = {
  why: 'Shorter replies in channels',
  cause: 'reflection week-2026-12-04',
  principles: '# How I work\n\n- short\n',
};

test('proposes the change, and reports the commit it landed as', async () => {
  const replayed = await replay(skills, {
    skill: 'develop-character',
    input: change,
    at: '2026-12-04T16:00:00Z',
    steps: [
      {
        call: 'self.develop',
        change,
        result: { kind: 'landed', sha: 'abc123' },
      },
    ],
  });
  expect(replayed.divergence).toBeUndefined();
  expect(replayed.ran.outcome).toEqual({
    kind: 'ok',
    output: { sha: 'abc123' },
  });
});

test('is blocked with the gate that refused it', async () => {
  const replayed = await replay(skills, {
    skill: 'develop-character',
    input: change,
    at: '2026-12-04T16:00:00Z',
    steps: [
      {
        call: 'self.develop',
        change,
        result: {
          kind: 'refused',
          reason: '"PRINCIPLES.md" already changed today',
        },
      },
    ],
  });
  expect(replayed.ran.outcome).toEqual({
    kind: 'blocked',
    reason: 'a gate refused it: "PRINCIPLES.md" already changed today',
  });
});

test('only proposes: it can reach nothing but the self area’s gates', async () => {
  expect(developCharacter.needs).toEqual({ self: ['propose'] });
  await expect(
    replay(skills, {
      skill: 'develop-character',
      input: { ...change, cause: 'a hunch' },
      at: '2026-12-04T16:00:00Z',
      steps: [],
    })
  ).rejects.toThrow('cause');
});
