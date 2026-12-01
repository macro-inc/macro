/**
 * Side decisions: one question to a model and its answer, with no tools, no
 * session and no coding agent. People's appraisals, a call's judge and its
 * ask-weigher use it. It goes through the same relay and gateways as a wake,
 * its span is a GenAI `chat` span with ids and counts only, and its cost is
 * spent on the same daily ledger.
 */
import type { AssistantMessage } from '@earendil-works/pi-ai';
import type { ModelRuntime } from '@earendil-works/pi-coding-agent';
import { modelName } from '../agent/pi/models.ts';
import type { ModelRole, Roles } from '../agent/roles.ts';
import { passthrough, type Trace } from '../agent/trace.ts';

export type SideCall = {
  readonly prompt: string;
  /** Replaces the model's system prompt; none by default. */
  readonly system?: string;
  /** Which role's model answers (`agent/roles.ts`); side questions ask `quick`. */
  readonly role: ModelRole;
  readonly timeoutMs: number;
  /** What it decides, for the ledger and the span, e.g. `people.ask`. */
  readonly purpose: string;
};

/** Asks one question; its answer's text, or throws. */
export type Side = (call: SideCall) => Promise<string>;

const text = (message: AssistantMessage): string =>
  message.content
    .flatMap((block) => (block.type === 'text' ? [block.text] : []))
    .join('');

export const sideCalls = ({
  roles,
  runtime,
  spend,
  trace = passthrough,
  now,
}: {
  readonly roles: Pick<Roles, ModelRole>;
  readonly runtime: () => Promise<ModelRuntime>;
  /** Records a call's cost on the daily ledger (`budget.ts` `recordSpend`). */
  readonly spend: (entry: object) => Promise<void>;
  readonly trace?: Trace;
  /** Milliseconds since the epoch, for the message's timestamp. */
  readonly now: () => number;
}): Side => {
  let made: Promise<ModelRuntime> | undefined;
  return ({ prompt, system, role, timeoutMs, purpose }) => {
    const { model, thinking } = roles[role];
    return trace(`chat ${modelName(model)}`, async (span) => {
      span.set('gen_ai.operation.name', 'chat');
      span.set('gen_ai.provider.name', model.provider);
      span.set('gen_ai.request.model', model.id);
      span.set('agent.side.purpose', purpose);
      span.set('agent.role', role);
      span.set('agent.thinking', thinking);
      made ??= runtime();
      const models = await made;
      const found = models.getModel(model.provider, model.id);
      if (found === undefined)
        throw new Error(`model_not_found: ${modelName(model)}`);
      const traceparent = span.traceparent();
      const answer = await models.completeSimple(
        found,
        {
          ...(system === undefined ? {} : { systemPrompt: system }),
          messages: [
            {
              role: 'user',
              content: [{ type: 'text', text: prompt }],
              timestamp: now(),
            },
          ],
        },
        {
          signal: AbortSignal.timeout(timeoutMs),
          // Pi's simple calls say "off" by asking for no reasoning.
          ...(thinking === 'off' ? {} : { reasoning: thinking }),
          ...(traceparent === undefined ? {} : { headers: { traceparent } }),
        }
      );
      span.set('gen_ai.usage.input_tokens', answer.usage.input);
      span.set('gen_ai.usage.output_tokens', answer.usage.output);
      span.set('gen_ai.usage.cache_read.input_tokens', answer.usage.cacheRead);
      span.set('gen_ai.response.finish_reasons', answer.stopReason);
      span.set('agent.cost_usd', answer.usage.cost.total);
      await spend({ event: purpose, cost_usd: answer.usage.cost.total });
      if (answer.stopReason === 'error' || answer.stopReason === 'aborted') {
        span.fail?.(answer.stopReason);
        throw new Error(
          `the model call ended with ${answer.stopReason}: ${answer.errorMessage ?? ''}`
        );
      }
      return text(answer);
    });
  };
};
