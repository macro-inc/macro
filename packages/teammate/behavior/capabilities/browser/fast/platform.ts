/**
 * The fast loop's models, through the platform with the agent's own
 * account: Jev's batched decisions through the platform and the quick
 * role's field text through the teammate's model gateway.
 */
import type { Macro } from '@macro-inc/sdk';
import type { Side } from '../../../context/side.ts';
import type { DecisionInput } from './decision.ts';
import type { Answers } from './loop.ts';
import { type TextContext, textInstructions } from './text.ts';

const fieldTimeoutMs = 10_000;

/** Asks every question of a cycle in one batched decision (`macro.ai.decideInBatches`), which carries the active span's trace. */
export const decideThroughMacro =
  (macro: () => Promise<Macro>) =>
  async ({
    input,
    questions,
  }: {
    readonly input: DecisionInput;
    readonly questions: Readonly<Record<string, string>>;
  }): Promise<Answers> => {
    const client = await macro();
    return client.ai.decideInBatches({ input, questions: { ...questions } });
  };

/** The text model's structured answer for one field. */
export const writeField =
  (side: Side) =>
  async (context: TextContext): Promise<unknown> => {
    const answer = await side({
      prompt: JSON.stringify(context),
      system: textInstructions,
      role: 'quick',
      timeoutMs: fieldTimeoutMs,
      purpose: 'browser.fast.field_text',
    });
    return JSON.parse(answer);
  };
