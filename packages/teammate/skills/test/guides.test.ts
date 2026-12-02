import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { guideFile, guides } from '../guides.ts';

const field = (text: string, name: string): string | undefined =>
  new RegExp(`^${name}:\\s*(.+)$`, 'm').exec(text)?.[1]?.trim();

test('every listed guide is a SKILL.md the plugin ships, under the name and license listed', async () => {
  for (const guide of guides) {
    const file = Bun.file(guideFile(join, guide));
    expect(await file.exists()).toBe(true);
    const text = await file.text();
    expect(field(text, 'name')).toBe(guide.name);
    expect(field(text, 'license')).toBe(guide.license);
    expect(guide.useWhen.startsWith('Use when ')).toBe(true);
    expect(guide.useWhen.length).toBeLessThanOrEqual(300);
  }
});
