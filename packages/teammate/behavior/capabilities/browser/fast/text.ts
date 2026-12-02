/**
 * TYPE_TEXT's value: a small fast model writes only the text for the chosen
 * field, from the goal, the field and the visible page, as a tiny JSON
 * object. Nothing it says is executed; it only becomes the field's value.
 * A secret never comes here: a password or code field escalates first.
 */
import { z } from 'zod';
import prompt from './text.md' with { type: 'text' };

/** What the text model sees. */
export type TextContext = {
  readonly goal: string;
  readonly field: {
    readonly role: string;
    readonly name: string;
    readonly value: string;
  };
  readonly page: { readonly title: string; readonly text: string };
  readonly recent: readonly string[];
};

/** The instructions the text model gets. */
export const textInstructions: string = prompt;

/** The longest value it may write. */
const mostValue = 2_000;

/** The JSON Schema its answer fills. */
export const textSchema = {
  type: 'object',
  properties: {
    text: {
      type: ['string', 'null'],
      maxLength: mostValue,
      description:
        'The exact text to enter in the field, or null when the goal does not give it.',
    },
  },
  required: ['text'],
  additionalProperties: false,
} as const;

const TextAnswer = z
  .object({ text: z.string().max(mostValue).nullable() })
  .strict();

/** The value to type, or undefined when the model said the goal doesn't give one. Throws on anything else. */
export const parseText = (answer: unknown): string | undefined => {
  const parsed = TextAnswer.safeParse(answer);
  if (!parsed.success)
    throw new Error(
      'the text model returned no valid field value; nothing typed'
    );
  const { text } = parsed.data;
  return text === null || text.trim() === '' ? undefined : text;
};

/** The longest page text the text model gets. */
export const mostPageText = 4_000;
