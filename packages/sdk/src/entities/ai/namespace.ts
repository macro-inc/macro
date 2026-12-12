import type {
  AiFeature,
  BatchDecisionRequest,
  BatchDecisionResponse,
  DecisionRequest,
  DecisionResponse,
  StructuredCompletionRequest,
  StructuredCompletionResponse,
  UsageRequest,
} from '../../../generated/cognition/types.gen';
import { iterate, MacroError, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { User } from '../users/user';
import {
  type AiUsageLedgerEntry,
  type AiUsageLedgerOptions,
  type AiUsagePrice,
  mapLedgerEntry,
  validateLedgerOptions,
} from './ledger';

/** Most questions `/decisions` takes in one request; more go to `/decisions/batch`. */
const MAX_DECISION_QUESTIONS = 32;

export type {
  AiFeature,
  AiUsageLedgerEntry,
  AiUsageLedgerOptions,
  AiUsagePrice,
  BatchDecisionRequest,
  BatchDecisionResponse,
  DecisionRequest,
  DecisionResponse,
  StructuredCompletionRequest,
  StructuredCompletionResponse,
};

/**
 * Shared cognition endpoints and AI usage inspection, scoped to the authenticated user.
 *
 * @routing Use when running structured generation, yes/no classification, or reading AI usage; not generating images (`macro.images`) or answering yourself.
 *
 * @agent Use `macro.ai.ledger()` to inspect the caller's own AI usage rows and
 * stored metered analytics cost (`costUsd` / `price`, which can change if the
 * usage row is repriced and is distinct from settled billing charges; check
 * `counted` for quota-counted calls). It streams invocations newest first,
 * auto-paginating with typed handles to sessions, routines, documents, chats,
 * email threads, and agent teammates. `macro.ai.usage()` is staff-only
 * (admin analytics).
 */
export class AiNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Stream the authenticated user's own AI usage ledger newest first,
   * auto-paginating with typed entity and attribution handles. `costUsd` and
   * `price` report stored metered analytics cost from `ai_usage` (can change
   * if the usage row is repriced; distinct from settled billing charges);
   * check `counted` to distinguish quota-counted calls.
   *
   * @readonly
   */
  ledger(options?: AiUsageLedgerOptions): AsyncGenerator<AiUsageLedgerEntry> {
    return iterate(
      'ai.ledger',
      options,
      {
        from: true,
        until: true,
        agentSession: true,
        countedOnly: true,
        pageSize: true,
      },
      () => {
        const query = validateLedgerOptions(options);
        return paginate(async (cursor) => {
          const response = unwrap(
            await this.client.cognition.listAiUsageLedger({
              query: {
                from: query.from,
                until: query.until,
                agent_session_id: query.agentSessionId,
                counted_only: query.countedOnly,
                limit: query.limit,
                cursor,
              },
            }),
          );
          return {
            items: response.entries.map((entry) =>
              mapLedgerEntry(this.client, entry),
            ),
            nextCursor: response.next_cursor ?? undefined,
          };
        });
      },
    );
  }

  /**
   * Read AI usage summaries over a time range. Staff/admin-only; use
   * `macro.ai.ledger()` for the authenticated user's own usage.
   *
   * @readonly
   */
  async usage(
    options: Omit<UsageRequest, 'include_users'> & { users?: User[] } = {},
  ) {
    const { users, ...rest } = options;
    return unwrap(
      await this.client.cognition.getUsageHandler({
        body: { ...rest, include_users: users?.map((u) => u.id) },
      }),
    );
  }

  /**
   * Generate an answer matching a JSON Schema. Set toolset to { type: 'none' }
   * to use only supplied context. Other toolsets can perform the requested
   * actions; always inspect outcome and toolActivity, including interruptions.
   *
   * @write
   */
  async structuredCompletion(
    request: StructuredCompletionRequest,
  ): Promise<StructuredCompletionResponse> {
    return unwrap(
      await this.client.cognition.structuredCompletion({ body: request }),
    );
  }

  /**
   * Ask 1 to 256 named yes/no questions about JSON input; each probability
   * estimates yes, from 0 to 1. This classifies supplied data without running
   * tools. More than 32 questions are asked through `decideInBatches`, and
   * the call throws if any of them goes unanswered; use `decideInBatches`
   * directly to keep the partial answers.
   *
   * @readonly
   */
  async decide(request: DecisionRequest): Promise<DecisionResponse> {
    if (Object.keys(request.questions).length <= MAX_DECISION_QUESTIONS) {
      return unwrap(await this.client.cognition.decisions({ body: request }));
    }
    const { probabilities, unanswered } = await this.decideInBatches(request);
    if (unanswered.length > 0) {
      throw new MacroError(
        `${unanswered.length} of ${Object.keys(request.questions).length} questions went unanswered (${unanswered.join(', ')}); use macro.ai.decideInBatches to keep the partial answers`,
      );
    }
    return { probabilities };
  }

  /**
   * Ask 1 to 256 named yes/no questions about JSON input at once, as
   * parallel requests of 32 under one deadline. Each probability estimates
   * yes, from 0 to 1; a question whose request failed or ran late is listed
   * in `unanswered` instead.
   *
   * @readonly
   */
  async decideInBatches(
    request: BatchDecisionRequest,
  ): Promise<BatchDecisionResponse> {
    return unwrap(
      await this.client.cognition.decisionsBatch({ body: request }),
    );
  }
}
