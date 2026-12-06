/**
 * Guides: Agent Skills (`SKILL.md`) this package ships in its plugin
 * directory (`plugin/skills/`), which the brain loads itself and applies
 * when they fit. They aren't run with runSkill: they shape how the agent
 * writes or works. They are listed beside the typed skills so findSkills
 * and describeSkill know them, with where they came from and their license.
 */
import { packagedSkills } from '../behavior/agent/skills.ts';

/** A packaged guide, as the skills catalog lists it. */
export type Guide = {
  /** Its directory under `plugin/skills/`, and the `name` in its SKILL.md. */
  readonly name: string;
  /** "Use when …": what findSkills matches. */
  readonly useWhen: string;
  /** What it must never be used for. */
  readonly never: string;
  /** `vendored` from another project under its license, or `macro`'s own. */
  readonly origin: 'vendored' | 'macro';
  readonly license: string;
};

export const guides: readonly Guide[] = [
  {
    name: 'humanizer',
    useWhen:
      'Use when you have drafted prose a person will read (a chat message, an email, a doc, a status update) and want it to read like you wrote it, without AI tells.',
    never:
      'Never for code, scripts, data, JSON, commit messages, tool arguments, or anything quoted back to a person.',
    origin: 'vendored',
    license: 'MIT',
  },
  {
    name: 'write-brain-tests',
    useWhen:
      'Use when you add or change a capability, skill or migration in your own brain, or a script you wrote has worked twice and should become a tested capability.',
    never:
      'Never to test other people’s code, or to skip a test: a new capability without one is refused by land.',
    origin: 'macro',
    license: 'AGPL-3.0',
  },
  {
    name: 'patch-library',
    useWhen:
      'Use when a bug in a library you run on (@macro-inc/teammate, @macro-inc/muppet, or another installed package) blocks you and you know the line that is wrong: patch it with patchLibrary, recordPatch and land.',
    never:
      'Never for your own code (change it in a worktree and land it), and never to change the guards, credentials, redaction, budget enforcement, the vault or patching itself.',
    origin: 'macro',
    license: 'AGPL-3.0',
  },
  {
    name: 'home-manager',
    useWhen:
      'Use when a tool you want is not on your computer, when you want one set up your way, or to see, undo or clean up what you installed: your environment is yours, in home/ with Home Manager.',
    never:
      'Never for your brain’s own JavaScript packages (package.json and bun.lock come with your computer image).',
    origin: 'macro',
    license: 'AGPL-3.0',
  },
];

/** The file a guide's instructions are in. */
export const guideFile = (
  join: (...parts: readonly string[]) => string,
  guide: Guide
): string => join(packagedSkills, guide.name, 'SKILL.md');
