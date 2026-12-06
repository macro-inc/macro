/**
 * Why a brain gateway refused a model call, as a code a runtime acts on: the
 * gateway's `RefusalCode` (`crates/ai/teammates/brain_gateway/core/src/rejection.rs`).
 * The codes and each gateway's refusal body are pinned in
 * `crates/ai/teammates/brain_gateway/contract/refusals.json`, which both ends test.
 */
import { z } from 'zod';

/** Every code a gateway refusal carries; the contract's `codes`. */
export const REFUSAL_CODES = ['out_of_ai_credits'] as const;

export type RefusalCode = (typeof REFUSAL_CODES)[number];

const isRefusalCode = (value: unknown): value is RefusalCode =>
  REFUSAL_CODES.some((code) => code === value);

/**
 * A refusal body in any provider's shape: OpenAI's names the code in
 * `error.code`; every shape leads `error.message` with it.
 */
const RefusalBody = z.object({
  error: z.object({
    code: z.union([z.string(), z.number()]).optional(),
    message: z.string().optional(),
  }),
});

/** The code a message starts with (`out_of_ai_credits: <prose>`), if any. */
const leadingCode = (message: string): RefusalCode | undefined => {
  const separator = message.indexOf(': ');
  if (separator < 0) return undefined;
  const token = message.slice(0, separator).trim();
  return isRefusalCode(token) ? token : undefined;
};

/** The refusal in a provider's JSON error body, if the text holds one. */
const bodyCode = (text: string): RefusalCode | undefined => {
  const start = text.indexOf('{');
  if (start < 0) return undefined;
  let parsed: unknown;
  try {
    parsed = JSON.parse(text.slice(start));
  } catch {
    return undefined;
  }
  const body = RefusalBody.safeParse(parsed);
  if (!body.success) return undefined;
  const { code, message } = body.data.error;
  if (isRefusalCode(code)) return code;
  return message === undefined ? undefined : leadingCode(message);
};

/**
 * The gateway's refusal code in a failed model call's error, if it is one.
 * Pi and its provider clients wrap the gateway's answer in their own words
 * (`provider_error: 403 {...}`, `OpenAI API error (403): <message>`): the
 * body is read where there is one, else the code that starts the gateway's
 * message after those words. The prose after the code is never read.
 */
export function refusalOf(error: string): RefusalCode | undefined {
  const fromBody = bodyCode(error);
  if (fromBody !== undefined) return fromBody;
  // Without a body, the gateway's message is the error's last `: `-led
  // segment that starts with a code: each wrapper adds one segment before it.
  let rest = error;
  for (;;) {
    const code = leadingCode(rest.replace(/^\d{3}\s+/, ''));
    if (code !== undefined) return code;
    const next = rest.indexOf(': ');
    if (next < 0) return undefined;
    rest = rest.slice(next + 2);
  }
}
