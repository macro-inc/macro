import type { AgentWithHarnessId } from '@queries/agents/agents';
import { createMemo, createSignal, Show } from 'solid-js';
import { type AgentKind, kindForHarness } from '../../core/agent-kind';
import { type AgentLook, nextAgentPortrait } from '../../core/agent-portrait';
import { personifiedAgents } from '../../core/personified-agents';
import { createAgentLooks } from '../../primitives/agent-looks';
import { NewAgentDialog } from '../new-agent-dialog/new-agent-dialog';
import {
  PersonifiedAgentsSection,
  type PersonifiedAgentsSectionProps,
} from './personified-agents-section';

export type PersonifiedAgentsProps = Omit<
  PersonifiedAgentsSectionProps,
  'onCreateAgent' | 'lookOf'
> & {
  /** Whose browser-local portrait looks to read and write. */
  ownerId: string | undefined;
  /** The full agent editor took over a draft and should be shown. */
  onOpenEditor: () => void;
  /** An agent was made from the short create form. */
  onAgentCreated: (agent: { id: string; kind: AgentKind }) => void;
};

/**
 * The agents section with its short create form, sharing the looks picked
 * for generated portraits so a new agent's row matches what was made.
 */
export function PersonifiedAgents(props: PersonifiedAgentsProps) {
  const [creating, setCreating] = createSignal(false);
  const looks = createMemo(() => createAgentLooks(props.ownerId));

  const created = (agent: AgentWithHarnessId, look: AgentLook) => {
    looks().keep(agent.bot.id, look);
    props.onAgentCreated({
      id: agent.bot.id,
      kind: kindForHarness(agent.harness),
    });
  };

  return (
    <>
      <PersonifiedAgentsSection
        roster={props.roster}
        loading={props.loading}
        availabilityLoading={props.availabilityLoading}
        error={props.error}
        conversations={props.conversations}
        search={props.search}
        activeConversationId={props.activeConversationId}
        onOpenAgent={props.onOpenAgent}
        lookOf={(agentId) => looks().look(agentId)}
        onCreateAgent={() => setCreating(true)}
      />
      <Show when={creating()}>
        <NewAgentDialog
          initialPortrait={nextAgentPortrait(
            personifiedAgents(props.roster).length
          )}
          onClose={() => setCreating(false)}
          onOpenEditor={() => {
            setCreating(false);
            props.onOpenEditor();
          }}
          onCreated={created}
        />
      </Show>
    </>
  );
}
