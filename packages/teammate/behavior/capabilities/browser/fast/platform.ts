/**
 * The fast loop's models, through the platform with the agent's own
 * account: Jev's batched decisions at cognition's `/decisions/batch` (the
 * relay adds the agent's key; admitted and metered per request of 32), and
 * the text model through `macro.ai.structuredCompletion`. No key here.
 */
import type { Macro } from '@macro-inc/sdk';
import { z } from 'zod';
import type { Relayed } from '../../../context/index.ts';
import { keyHeader } from '../../../context/relay.ts';
import type { DecisionInput } from './decision.ts';
import type { Answers } from './loop.ts';
import { type TextContext, textInstructions, textSchema } from './text.ts';

/** The relay's path to Jev's batched decisions. */
export const decisionsRoute = 'cognition/decisions/batch';

/**
 * The text model: the plan-free model, thinking low, which every agent's
 * owner can run. TYPE_TEXT only copies a value out of the goal.
 */
export const textModel = 'google/gemini-4-hydrogen';

const BatchAnswer = z.object({
  probabilities: z.record(z.string(), z.number().min(0).max(1)),
  unanswered: z.array(z.string()),
});

const Refusal = z.object({ code: z.string() });

/** Asks every question of a cycle in one request; a refusal throws with its code, never page text. */
export const decideThroughRelay =
  ({
    relay,
    send,
  }: {
    readonly relay: () => Promise<Relayed>;
    readonly send: (request: Request) => Promise<Response>;
  }) =>
  async ({
    input,
    questions,
    traceparent,
  }: {
    readonly input: DecisionInput;
    readonly questions: Readonly<Record<string, string>>;
    readonly traceparent?: string;
  }): Promise<Answers> => {
    const { url, token } = await relay();
    const response = await send(
      new Request(`${url.replace(/\/+$/, '')}/${decisionsRoute}`, {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          [keyHeader]: token,
          ...(traceparent === undefined ? {} : { traceparent }),
        },
        body: JSON.stringify({ input, questions }),
      })
    );
    const body: unknown = await response.json().catch(() => undefined);
    if (!response.ok) {
      const refusal = Refusal.safeParse(body);
      throw new Error(
        `Jev refused the decision (HTTP ${response.status}${refusal.success ? `, ${refusal.data.code}` : ''})`
      );
    }
    const answer = BatchAnswer.safeParse(body);
    if (!answer.success) throw new Error("Jev's answer was unreadable");
    return answer.data;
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
