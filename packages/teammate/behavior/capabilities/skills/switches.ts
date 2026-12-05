/**
 * Turning skills off. The first layer that says off wins: an operator hold
 * on a skill version (later, from the rollout operator), then the owner's
 * `config/skills.json` in the agent's repository, then the skill's own
 * preconditions when it runs. A skill that is off isn't suggested, and
 * runSkill returns `blocked` with why.
 */
import { z } from 'zod';
import type { Listed } from './library.ts';
import { fullName } from './skill.ts';

/** `config/skills.json`: the skills the owner turned off, by bare or full name. */
export const SkillsConfig = z.strictObject({
  disabled: z.array(z.string().min(1)),
});
export type SkillsConfig = z.infer<typeof SkillsConfig>;

/** The owner's switches from the file's text; no file means every skill is on. A file that isn't one throws, naming it. */
export const parseSkillsConfig = (
  text: string | undefined,
  path: string
): SkillsConfig => {
  if (text === undefined) return { disabled: [] };
  const wrong = (why: string) =>
    new Error(
      `${path} isn't a skills config ({ "disabled": ["<skill>"] }): ${why}`
    );
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    throw wrong('not JSON');
  }
  const parsed = SkillsConfig.safeParse(json);
  if (!parsed.success)
    throw wrong(parsed.error.issues.map((issue) => issue.message).join('; '));
  return parsed.data;
};

export const ownerOff = 'turned off by your owner in config/skills.json';

/** The skills with the owner's switches applied: each named one is off. */
export const switched = (
  skills: readonly Listed[],
  config: SkillsConfig
): readonly Listed[] => {
  const off = new Set(config.disabled);
  return skills.map((listed) =>
    listed.off === undefined &&
    (off.has(listed.skill.name) ||
      off.has(fullName(listed.source, listed.skill.name)))
      ? { ...listed, off: ownerOff }
      : listed
  );
};
