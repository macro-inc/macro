/**
 * The evaluation set: the spec's 24 tasks from real wake kinds (spec,
 * "Evaluation"), 4 on conversation discipline from live DMs, 4 on Macro
 * itself (its mention chips, the SDK rather than the browser, no sign-up, a
 * screenshot Macro won't hand over),
 * 1 on turning down someone else's errand, 1 on confirming its own sign-up
 * with the code a site mailed it, without writing the code down, and 3 on
 * the owner's time zone (known from Macro; unknown, so asked once and used
 * as answered).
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
