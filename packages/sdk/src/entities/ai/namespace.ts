import { match } from 'ts-pattern';
import type {
  BreakdownPeriod,
  UsageCategory,
  UsageSource,
} from '../../../generated/auth/types.gen';
import type {
  BatchDecisionRequest,
  BatchDecisionResponse,
  DecisionRequest,
  DecisionResponse,
  StructuredCompletionRequest,
  StructuredCompletionResponse,
  UsageRequest,
} from '../../../generated/cognition/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { AgentSession } from '../agent-sessions/agent-session';
import { Routine } from '../routines/routine';
import { User } from '../users/user';

/** A part of a billing period's counted AI usage. */
export type AiUsageShare = {
  /** Percent of the period's usage, 0 to 100. */
  percentOfUsage: number;
  /** Percent of the period's limit; absent when the plan has no limit. */
  percentOfLimit?: number;
};

/** The routine, agent teammate or agent session behind part of a category. */
export type AiUsageSource =
  | { kind: 'routine'; routine: Routine }
  | { kind: 'agentTeammate'; agent: User }
  | { kind: 'agentSession'; session: AgentSession }
  /** A kind of source this SDK version doesn't know yet. */
  | { kind: 'unknown' };

/** What a billing period's counted AI usage went to. */
export type AiUsageBreakdown = {
  /** Period start, ISO 8601. */
  periodStart: string;
  /** Period end (exclusive), ISO 8601. */
  periodEnd: string;
  /** Percent of the period's limit used; absent when the plan has no limit. */
  percentOfLimitUsed?: number;
  /** Categories with usage, largest first. */
  categories: Array<
    AiUsageShare & {
      category: UsageCategory;
      /** Its largest sources (up to ten), largest first. Documents, SDK & API
       * and Other name none. */
      top: Array<AiUsageShare & { source: AiUsageSource }>;
    }
  >;
};

export type {
  BatchDecisionRequest,
  BatchDecisionResponse,
  DecisionRequest,
  DecisionResponse,
  StructuredCompletionRequest,
  StructuredCompletionResponse,
};

/**
 * Shared cognition endpoints, charged to the authenticated acting user.
 *
 * @routing Use when asking a model to answer named yes/no questions or fill a JSON Schema from content you supply, or when reading AI usage and what it went to (routines, sessions) to refine costly ones; not generating images (`macro.images`) or answering the user yourself.
 */
export class AiNamespace {
  /**
   * Read AI usage over a time range, optionally restricting it to users.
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
   * What the signed-in user's AI usage in the current (default) or previous
   * billing period went to: each category's share of the usage and of the
   * plan's limit, with the routines, agent teammates and agent sessions that
   * used the most. Only usage that counts against the limit is included.
   *
   * @readonly
   */
  async usageBreakdown(
    options: { period?: BreakdownPeriod } = {},
  ): Promise<AiUsageBreakdown> {
    const breakdown = unwrap(
      await this.client.auth.getAiUsageBreakdown({
        query: { period: options.period },
      }),
    );
    const share = (part: {
      percentOfUsage: number;
      percentOfLimit?: number | null;
    }): AiUsageShare => ({
      percentOfUsage: part.percentOfUsage,
      percentOfLimit: part.percentOfLimit ?? undefined,
    });
    return {
      periodStart: breakdown.periodStart,
      periodEnd: breakdown.periodEnd,
      percentOfLimitUsed: breakdown.percentOfLimitUsed ?? undefined,
      categories: breakdown.categories.map((category) => ({
        category: category.category,
        ...share(category),
        top: category.top.map((entry) => ({
          source: this.source(entry.source),
          ...share(entry),
        })),
      })),
    };
  }

  private source(source: UsageSource): AiUsageSource {
    return match(source)
      .with({ type: 'routine' }, ({ id }) => ({
        kind: 'routine' as const,
        routine: Routine.byId(this.client, id),
      }))
      .with({ type: 'agent_teammate' }, ({ id }) => ({
        kind: 'agentTeammate' as const,
        agent: User.byId(this.client, id),
      }))
      .with({ type: 'agent_session' }, ({ id }) => ({
        kind: 'agentSession' as const,
        session: AgentSession.byId(this.client, id),
      }))
      .exhaustive((): AiUsageSource => ({ kind: 'unknown' }));
  }

  constructor(private readonly client: MacroClient) {}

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
