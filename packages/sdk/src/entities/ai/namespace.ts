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
import { iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { User } from '../users/user';
import {
  type AiUsageLedgerEntry,
  type AiUsageLedgerOptions,
  type AiUsagePrice,
  mapLedgerEntry,
  toIsoTimestamp,
} from './ledger';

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
 * Shared cognition endpoints and AI usage inspection, scoped to the authenticated acting user.
 *
 * @routing Use when running structured generation, yes/no classification, or reading AI usage; not generating images (`macro.images`) or answering yourself.
 *
 * @agent Use `macro.ai.ledger()` to investigate where the user's AI usage or
 * spend is going. It streams the caller's own invocations newest first,
 * auto-paginating with typed handles to sessions, routines, documents, chats,
 * email threads, and agent teammates. `macro.ai.usage()` is admin-only
 * (`@macro.com`).
 */
export class AiNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Stream the authenticated user's own AI usage ledger newest first,
   * auto-paginating with typed entity and attribution handles.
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
      () =>
        paginate(async (cursor) => {
          const response = unwrap(
            await this.client.cognition.listAiUsageLedger({
              query: {
                from: toIsoTimestamp(options?.from),
                until: toIsoTimestamp(options?.until),
                agent_session_id: options?.agentSession?.id,
                counted_only: options?.countedOnly,
                limit: options?.pageSize,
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
        }),
    );
  }

  /**
   * Read AI usage summaries over a time range. Admin-only (`@macro.com`); use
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
   * Ask named yes/no questions about JSON input. Each probability estimates
   * yes, from 0 to 1. This classifies supplied data without running tools.
   *
   * @readonly
   */
  async decide(request: DecisionRequest): Promise<DecisionResponse> {
    return unwrap(await this.client.cognition.decisions({ body: request }));
  }

  /**
   * Ask up to 256 named yes/no questions about JSON input at once, as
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
