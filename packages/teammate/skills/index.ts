/**
 * The skills this package ships, as `macro/<name>`. A skill merged here
 * reaches every thin teammate with the next runtime release: no repository
 * edit. Each lives in `skills/<name>/` with its guidance and replay tests.
 */
import type { Skill } from '../behavior/capabilities/skills/skill.ts';
import { developCharacter } from './develop-character/skill.ts';
import { logIn } from './log-in/skill.ts';
import { readCode } from './read-code/skill.ts';
import { reflectWeek } from './reflect-week/skill.ts';
import { signUp } from './sign-up/skill.ts';
import { tidyMemory } from './tidy-memory/skill.ts';
import { tuneSchedules } from './tune-schedules/skill.ts';

export const packageSkills: readonly Skill[] = [
  readCode,
  signUp,
  logIn,
  tuneSchedules,
  reflectWeek,
  tidyMemory,
  developCharacter,
];
