import { useChannelDirectory } from '@core/context/channels';
import type { AgentWithHarnessId } from '@queries/agents/agents';
import {
  useSetAgentAvatarMutation,
  useUploadAgentAvatarMutation,
} from '@queries/agents/avatar';
import { getTypingAgents } from '@queries/messages/typing';
import { createMemo, createSignal, Show } from 'solid-js';
import { portraitImageFile } from '../../components/personified-agent/portrait-image';
import {
  type AgentLook,
  assignAgentPortraits,
  nextAgentPortrait,
} from '../../core/agent-portrait';
import {
  type AgentDmFact,
  personifiedAgents,
} from '../../core/personified-agents';
import { createAgentLooks } from '../../primitives/agent-looks';
import {
  createPortraitAvatarBackfill,
  type PortraitlessAgent,
} from '../../primitives/portrait-avatar-backfill';
import { NewAgentDialog } from '../new-agent-dialog/new-agent-dialog';
import {
  PersonifiedAgentsSection,
  type PersonifiedAgentsSectionProps,
} from './personified-agents-section';

export type PersonifiedAgentsProps = Omit<
  PersonifiedAgentsSectionProps,
  'onCreateAgent' | 'onOpenAgent' | 'lookOf' | 'dms'
> & {
  /** Whose browser-local portrait looks to read and write. */
  ownerId: string | undefined;
  /** The full agent editor took over a draft and should be shown. */
  onOpenEditor: () => void;
  /** Shows the direct message with the bot beside the sidebar. */
  onOpenAgentDm: (botId: string) => void;
};

/**
 * The agents section with its short create form. An agent is talked to in
 * its direct message, so rows open it and read their status and line from
 * it too, and the looks picked for generated portraits are shared so a new
 * agent's row matches what was made.
 */
export function PersonifiedAgents(props: PersonifiedAgentsProps) {
  const [creating, setCreating] = createSignal(false);
  const looks = createMemo(() => createAgentLooks(props.ownerId));
  const directory = useChannelDirectory();

  // From the channel directory the app already keeps and the typing it
  // already receives: no request per agent.
  const dms = createMemo(() => {
    const facts: AgentDmFact[] = [];

    for (const channel of directory.channels()) {
      const agent = channel.agentDm;
      if (!agent) continue;

      const message = channel.latestMessage;
      const shown = message && !message.deletedAt ? message : undefined;
      facts.push({
        botId: agent.botId,
        channelId: channel.id,
        working: getTypingAgents({ type: 'channel', id: channel.id }).size > 0,
        latest: shown && {
          text: shown.content,
          at: Date.parse(shown.createdAt),
          fromAgent: shown.senderId.endsWith(agent.botId),
        },
      });
    }
    return facts;
  });

  // The viewer's own agents without a picture get their generated face as
  // one, so it follows them into mentions, messages and comments.
  const uploadAvatar = useUploadAgentAvatarMutation();
  const setAvatar = useSetAgentAvatarMutation();
  const portraitless = createMemo((): PortraitlessAgent[] => {
    const agents = personifiedAgents(props.roster);
    const portraits = assignAgentPortraits(agents, (agentId) =>
      looks().look(agentId)
    );
    return agents.flatMap((agent) => {
      const portrait = portraits.get(agent.id);
      if (!agent.botId || agent.avatarUrl || !portrait) return [];
      if (!props.ownerId || agent.ownerId !== props.ownerId) return [];
      return [{ botId: agent.botId, portrait }];
    });
  });
  createPortraitAvatarBackfill({
    agents: portraitless,
    imageOf: portraitImageFile,
    upload: (file) => uploadAvatar.mutateAsync(file),
    save: (botId, avatarUrl) => setAvatar.mutateAsync({ botId, avatarUrl }),
  });

  const created = (agent: AgentWithHarnessId, look: AgentLook) => {
    looks().keep(agent.bot.id, look);
    props.onOpenAgentDm(agent.bot.id);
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
        activeDmChannelId={props.activeDmChannelId}
        dms={dms()}
        onOpenAgent={(agent) => {
          if (agent.botId) props.onOpenAgentDm(agent.botId);
        }}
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
