/**
 * A change to what a skill does raises its version: the version is what
 * runs, spans, the dashboard and operator holds count by, so a changed
 * skill under an old number would mix its outcomes with the old one's.
 * `versions.json` records each package skill's version with a hash of its
 * folder (tests aside). A folder that changed without a raise fails here;
 * after raising, `UPDATE_SKILL_VERSIONS=1 bun test skills/test/versions.test.ts`
 * writes the new record.
 */
import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { z } from 'zod';
import { packageSkills } from '../index.ts';

const root = join(import.meta.dir, '..');
const recordFile = join(root, 'versions.json');
const updating = process.env.UPDATE_SKILL_VERSIONS === '1';

const Record = z.record(
  z.string(),
  z.object({ version: z.number().int().positive(), hash: z.string() })
);
type Record = z.infer<typeof Record>;

/** A hash of a skill's folder: every file but its tests, by path and content. */
const folderHash = async (name: string): Promise<string> => {
  const folder = join(root, name);
  const files = [...new Bun.Glob('**/*').scanSync({ cwd: folder })]
    .filter((file) => !file.split('/').includes('test'))
    .sort();
  const hasher = new Bun.CryptoHasher('sha256');
  for (const file of files) {
    hasher.update(`${file}\n`);
    hasher.update(await Bun.file(join(folder, file)).arrayBuffer());
    hasher.update('\n');
  }
  return hasher.digest('hex');
};

test("a skill's version is raised whenever its folder changes", async () => {
  const recorded = Record.parse(JSON.parse(await Bun.file(recordFile).text()));
  const now: Record = Object.fromEntries(
    await Promise.all(
      packageSkills.map(async (skill) => [
        skill.name,
        { version: skill.version, hash: await folderHash(skill.name) },
      ])
    )
  );
  const unraised = Object.entries(now).flatMap(([name, { version, hash }]) => {
    const before = recorded[name];
    return before !== undefined &&
      before.hash !== hash &&
      version <= before.version
      ? [
          `${name}: changed at version ${version}; raise it above ${before.version}`,
        ]
      : [];
  });
  const lowered = Object.entries(now).flatMap(([name, { version }]) => {
    const before = recorded[name];
    return before !== undefined && version < before.version
      ? [`${name}: version ${version} is below ${before.version}`]
      : [];
  });
  // Checked before any update: rewriting the record never hides a missing raise.
  expect([...unraised, ...lowered]).toEqual([]);
  if (updating) {
    await Bun.write(recordFile, `${JSON.stringify(now, null, 2)}\n`);
    return;
  }
  // The record is current, so the next change is compared with this one.
  expect(now).toEqual(recorded);
});
