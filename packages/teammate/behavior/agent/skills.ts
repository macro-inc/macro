/** Where the skills this package ships are, whichever brain loads them. */
import { dirname, join } from 'node:path';

/** A Claude Code plugin directory: `.claude-plugin/plugin.json` and `skills/<name>/SKILL.md`. */
export const packagedPlugin = join(
  dirname(import.meta.path),
  '..',
  '..',
  'plugin'
);

/** The same skills for Pi's `skillPaths`. */
export const packagedSkills = join(packagedPlugin, 'skills');
