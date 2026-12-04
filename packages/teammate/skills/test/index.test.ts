import { expect, test } from 'bun:test';
import { contract } from '../../behavior/capabilities/skills/library.ts';
import { packageSkills } from '../index.ts';

test('every package skill has its own name and guidance', () => {
  const names = packageSkills.map((skill) => skill.name);
  expect(new Set(names).size).toBe(names.length);
  for (const skill of packageSkills) {
    expect(skill.guidance.trim()).not.toBe('');
    expect(contract({ source: 'macro', skill })).toContain(
      `macro/${skill.name}`
    );
  }
});
