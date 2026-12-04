/**
 * The evaluation set: the spec's 24 tasks from real wake kinds (spec,
 * "Evaluation"), 4 on conversation discipline from live DMs, 3 on Macro
 * itself (its mention chips, the SDK rather than the browser, no sign-up),
 * and 1 on turning down someone else's errand.
 */
import type { Fixture } from '../fixture.ts';
import { browserFixtures } from './browser.ts';
import { chatFixtures } from './chat.ts';
import { conversationFixtures } from './conversation.ts';
import { macroFixtures } from './macro.ts';
import { mailFixtures } from './mail.ts';
import { selfFixtures } from './self.ts';
import { workFixtures } from './work.ts';

export const fixtures: readonly Fixture[] = [
  ...chatFixtures,
  ...conversationFixtures,
  ...macroFixtures,
  ...workFixtures,
  ...browserFixtures,
  ...selfFixtures,
  ...mailFixtures,
];
