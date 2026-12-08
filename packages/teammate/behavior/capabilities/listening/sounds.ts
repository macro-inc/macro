/**
 * The sounds model: one window of the capture to the `listen` role's model
 * (Gemini, the one brain-gateway provider that hears audio, inline as WAV),
 * and its answer: the non-speech sounds, the music, and whether the window
 * has what the agent listens for. The request and the answer's reading are
 * pure; `context.ts` sends it.
 */
import { z } from 'zod';
import { fill } from '../../prompt/fill.ts';
import prompt from './sounds.md' with { type: 'text' };

/** What one window sounded like. */
export type SoundReport = {
  readonly sounds: readonly string[];
  readonly music: string | null;
  /** Whether the window has what the session listens for. */
  readonly heard: boolean;
  /** What in it was, when heard. */
  readonly what: string;
};

export type SoundsQuestion = {
  /** The agent's name. */
  readonly name: string;
  readonly purpose: string;
  readonly listenFor?: string;
  readonly seconds: number;
  /** The window as a WAV file. */
  readonly wav: Uint8Array;
};

const listenForLine = (listenFor: string | undefined): string =>
  listenFor === undefined
    ? 'It is listening for nothing in particular: `heard` is false.'
    : `It is listening for: ${listenFor}`;

/** The `generateContent` body for one window. */
export const soundsRequest = (question: SoundsQuestion) => ({
  contents: [
    {
      role: 'user',
      parts: [
        {
          text: fill(prompt, {
            name: question.name,
            purpose: question.purpose,
            seconds: String(question.seconds),
            listenFor: listenForLine(question.listenFor),
          }),
        },
        {
          inlineData: {
            mimeType: 'audio/wav',
            data: Buffer.from(question.wav).toString('base64'),
          },
        },
      ],
    },
  ],
  generationConfig: { responseMimeType: 'application/json' },
});

const Answer = z.object({
  candidates: z
    .array(
      z.object({
        content: z
          .object({
            parts: z.array(z.object({ text: z.string().optional() })),
          })
          .optional(),
      })
    )
    .min(1),
  usageMetadata: z
    .object({
      promptTokenCount: z.number().optional(),
      candidatesTokenCount: z.number().optional(),
    })
    .optional(),
});

const Report = z.object({
  sounds: z.array(z.string()).default([]),
  music: z.string().nullable().default(null),
  heard: z.boolean().default(false),
  what: z.string().default(''),
});

/** The model's answer: the report, and the tokens it counted; throws on an answer that isn't one. */
export const soundsAnswer = (
  body: unknown
): {
  readonly report: SoundReport;
  readonly inputTokens: number;
  readonly outputTokens: number;
} => {
  const answer = Answer.parse(body);
  const text = (answer.candidates[0]?.content?.parts ?? [])
    .map((part) => part.text ?? '')
    .join('');
  const report = Report.parse(JSON.parse(text));
  return {
    report,
    inputTokens: answer.usageMetadata?.promptTokenCount ?? 0,
    outputTokens: answer.usageMetadata?.candidatesTokenCount ?? 0,
  };
};
