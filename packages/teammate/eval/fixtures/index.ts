/**
 * The evaluation set: the spec's 24 tasks from real wake kinds (spec,
 * "Evaluation"), and 3 on conversation discipline from a live DM.
 */
import type { Fixture } from '../fixture.ts';
import { browserFixtures } from './browser.ts';
import { chatFixtures } from './chat.ts';
import { conversationFixtures } from './conversation.ts';
import { selfFixtures } from './self.ts';
import { workFixtures } from './work.ts';

export const fixtures: readonly Fixture[] = [
  ...chatFixtures,
  ...conversationFixtures,
  ...workFixtures,
  ...browserFixtures,
  ...selfFixtures,
];
