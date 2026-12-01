/** The evaluation set: 24 tasks from real wake kinds (spec, "Evaluation"). */
import type { Fixture } from '../fixture.ts';
import { browserFixtures } from './browser.ts';
import { chatFixtures } from './chat.ts';
import { selfFixtures } from './self.ts';
import { workFixtures } from './work.ts';

export const fixtures: readonly Fixture[] = [
  ...chatFixtures,
  ...workFixtures,
  ...browserFixtures,
  ...selfFixtures,
];
