import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableConversationDefaults } from '@core/constant/featureFlags';
import {
  useConversationDefaultsQuery,
  useSetConversationDefaultsMutation,
} from '@queries/agents/conversation-defaults';
import type { AgentDefaultsBody } from '@service-agent-harness/client';
import {
  type ConversationDefault,
  type ConversationDefaults,
  savedConversationDefault,
} from '../core/conversation-defaults';
import type { AgentsMode } from '../core/mode';

function defaultFromBody(
  body: AgentDefaultsBody['chat']
): ConversationDefault | undefined {
  if (!body) return;
  return savedConversationDefault(body.agentId, body.model);
}

function bodyFromDefault(
  value: ConversationDefault | undefined
): AgentDefaultsBody['chat'] {
  if (!value) return null;
  return { agentId: value.agentId, model: value.model ?? null };
}

/**
 * The user's saved defaults for new conversations, behind
 * {@link enableConversationDefaults}. While the flag is off or the read is
 * pending there are none, so composers keep their own choice.
 */
export function createConversationDefaults() {
  const flag = useFeatureFlag(enableConversationDefaults);
  const enabled = () => flag().enabled;
  const query = useConversationDefaultsQuery(enabled);
  const mutation = useSetConversationDefaultsMutation();

  const defaults = (): ConversationDefaults => {
    if (!enabled() || !query.isSuccess) return {};
    return {
      chat: defaultFromBody(query.data.chat),
      code: defaultFromBody(query.data.code),
    };
  };

  /**
   * Replaces one mode's default, keeping the other. Refused until the saved
   * defaults have loaded, so a save can't clear the mode it didn't name.
   */
  const save = async (
    mode: AgentsMode,
    value: ConversationDefault | undefined
  ): Promise<boolean> => {
    if (!enabled() || !query.isSuccess) return false;
    const next = { ...defaults(), [mode]: value };
    await mutation.mutateAsync({
      chat: bodyFromDefault(next.chat),
      code: bodyFromDefault(next.code),
    });
    return true;
  };

  return {
    enabled,
    /** Saved defaults are known (or the feature is off). */
    loaded: () => !enabled() || query.isSuccess,
    /** The read has finished, saved or failed (or the feature is off). */
    settled: () => !enabled() || !query.isPending,
    defaults,
    save,
  };
}

export type ConversationDefaultsSource = ReturnType<
  typeof createConversationDefaults
>;
