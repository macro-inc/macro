/**
 * The fast loop's models, through the platform with the agent's own
 * account: Jev's batched decisions (`macro.ai.decideInBatches`, cognition's
 * `/decisions/batch`, admitted and metered per request of 32) and the text
 * model (`macro.ai.structuredCompletion`). No key here.
 */
import type { Macro } from '@macro-inc/sdk';
import type { DecisionInput } from './decision.ts';
import type { Answers } from './loop.ts';
import { type TextContext, textInstructions, textSchema } from './text.ts';

/**
 * The text model: the plan-free model, thinking low, which every agent's
 * owner can run. TYPE_TEXT only copies a value out of the goal.
 */
export const textModel = 'google/gemini-4-hydrogen';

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
export const writeThroughMacro =
  (macro: () => Promise<Macro>) =>
  async (context: TextContext): Promise<unknown> => {
    const client = await macro();
    const { outcome } = await client.ai.structuredCompletion({
      prompt: JSON.stringify(context),
      additional_instructions: textInstructions,
      model: textModel,
      output_schema: { name: 'field_text', schema: textSchema },
      toolset: { type: 'none' },
      thinking: 'low',
    });
    if (outcome.status !== 'completed')
      throw new Error('the text model stopped before answering');
    return outcome.result;
  };
