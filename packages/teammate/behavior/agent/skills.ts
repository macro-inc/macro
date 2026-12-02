/** Where the skills this package ships are. */
import { dirname, join } from 'node:path';

/** The package's `plugin/` directory, which holds `skills/<name>/SKILL.md`. */
export const packagedPlugin = join(
  dirname(import.meta.path),
  '..',
  '..',
  'plugin'
);

/** The skills directory every Pi session loads (`additionalSkillPaths` in `context/pi.ts`). */
export const packagedSkills = join(packagedPlugin, 'skills');
