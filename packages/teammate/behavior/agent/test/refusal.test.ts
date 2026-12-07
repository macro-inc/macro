import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { outOfCredits } from '../billing.ts';
import { REFUSAL_CODES, refusalOf } from '../refusal.ts';

/** The gateways' refusal contract, which their Rust tests pin too. */
const contract = JSON.parse(
  readFileSync(
    join(
      import.meta.dir,
      '../../../../../crates/ai/teammates/brain_gateway/contract/refusals.json'
    ),
    'utf8'
  )
) as {
  codes: string[];
  outOfAiCredits: {
    status: number;
    bodies: Record<string, { error: { message: string } }>;
  };
};

test('the runtime knows every refusal code the gateways send', () => {
  expect(contract.codes).toEqual([...REFUSAL_CODES]);
});

test('every gateway refusal for credits reads as out of credits, however its client wraps it', () => {
  const { status, bodies } = contract.outOfAiCredits;
  for (const [gateway, body] of Object.entries(bodies)) {
    const json = JSON.stringify(body);
    const message = body.error.message;
    // How Pi's provider clients surface the answer, and Pi's own prefix.
    const surfaced = [
      `${status} ${json}`,
      `${status}: ${json}`,
      `${status} ${message}`,
      `Anthropic API error (${status}): ${json}`,
      `OpenAI API error (${status}): ${message}`,
      message,
    ];
    for (const text of surfaced)
      for (const error of [text, `provider_error: ${text}`]) {
        expect({ gateway, error, code: refusalOf(error) }).toEqual({
          gateway,
          error,
          code: 'out_of_ai_credits',
        });
        expect(outOfCredits(error)).toBe(true);
      }
  }
});

test('a refusal is its code, never the prose or a longer word', () => {
  expect(refusalOf('provider_error: not_out_of_ai_credits: x')).toBeUndefined();
  expect(refusalOf('provider_error: out_of_ai_credits')).toBeUndefined();
  expect(
    refusalOf(
      "provider_error: 403 You've used this period's included AI. Add credits or turn on automatic reload to keep going."
    )
  ).toBeUndefined();
  expect(
    refusalOf(
      'provider_error: 403 {"type":"error","error":{"type":"permission_error","message":"this agent may not spend Macro credits"}}'
    )
  ).toBeUndefined();
  expect(refusalOf('provider_error: 500 {"error": broken')).toBeUndefined();
});
