import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { useSessionActivity } from '@core/agent-session/session-activity';
import { unreadFilterFn } from '@entity/utils/filter';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Key } from '@solid-primitives/keyed';
import { cn } from '@ui';
import { createMemo, createSignal, Match, Show, Switch } from 'solid-js';
import { PersonifiedAgentRow } from '../../components/personified-agent/row';
import { PersonifiedAgentSkeleton } from '../../components/personified-agent/skeleton';
import { conversationState } from '../../core/conversation-state';
import {
  AGENT_ROW_LIMIT,
  type AgentConversationFact,
  type AgentPresence,
  type AgentUnavailability,
  agentPresence,
  agentUnavailability,
  bareBotId,
  conversationsByAgent,
  foldAgents,
  matchAgents,
  personifiedAgents,
} from '../../core/personified-agents';
import {
  type AgentConversationEntity,
  conversationBotId,
  conversationTimestamp,
} from '../../core/recent-conversations';
import type { RosterAgent } from '../../core/roster';

export type PersonifiedAgentsSectionProps = {
  roster: readonly RosterAgent[];
  /** The saved agents are on their first load. */
  loading: boolean;
  /** Machine and Cursor status are not known yet. */
  availabilityLoading: boolean;
  /** The saved agents failed to load. */
  error: boolean;
  /** The viewer's loaded, unarchived conversations, whatever the search. */
  conversations: readonly AgentConversationEntity[];
  search: string;
  activeConversationId?: string;
  /** Opens the agent: its newest conversation when it has one. */
  onOpenAgent: (
    agent: RosterAgent,
    latest: AgentConversationEntity | undefined,
    event: MouseEvent
  ) => void;
  onCreateAgent: () => void;
};

function conversationFact(
  conversation: AgentConversationEntity
): AgentConversationFact {
  return {
    id: conversation.id,
    botId: conversationBotId(conversation),
    state:
      conversation.type === 'agent_session'
        ? conversationState(conversation.status, conversation.turnState)
        : 'dormant',
    unread: unreadFilterFn(conversation),
    updatedAt: conversationTimestamp(conversation),
    title: conversation.name,
  };
}

function presenceLabel(presence: AgentPresence): string {
  if (presence === 'waiting') return t('agentWork.waitingOnYou');
  if (presence === 'working') return t('agentWork.rowWorking');
  if (presence === 'unread') return t('agentWork.rowUnread');
  return t('agentWork.idle');
}

function unavailabilityLabel(reason: AgentUnavailability): string {
  if (reason === 'needsAccess') return t('agentWork.agentNeedsAccess');
  if (reason === 'poweredOff') return t('agentWork.agentPoweredOff');
  if (reason === 'offline') return t('agentWork.agentOffline');
  return t('agentWork.agentNeedsCursor');
}

function AgentRow(props: {
  agent: RosterAgent;
  conversations: readonly AgentConversationFact[];
  availabilityLoading: boolean;
  active: boolean;
  onOpen: (event: MouseEvent) => void;
}) {
  const latest = () => props.conversations[0];
  const activity = useSessionActivity(() => latest()?.id);
  const unavailable = () =>
    agentUnavailability(props.agent, props.availabilityLoading);

  // An agent that cannot run says so; otherwise its newest conversation
  // speaks: the live line while that one is running, else its title.
  const line = () => {
    const reason = unavailable();
    if (reason) return unavailabilityLabel(reason);

    const conversation = latest();
    if (!conversation) return t('agentWork.noConversationsYet');

    const running =
      conversation.state === 'working' || conversation.state === 'starting';
    const live = running ? activity() : undefined;
    return live || conversation.title || t('agentWork.untitledConversation');
  };
  const presence = () => agentPresence(props.conversations);

  return (
    <PersonifiedAgentRow
      agentId={props.agent.id}
      name={props.agent.name}
      avatarUrl={props.agent.avatarUrl}
      presence={presence()}
      presenceLabel={presenceLabel(presence())}
      line={line()}
      unavailable={!!unavailable()}
      active={props.active}
      onOpen={props.onOpen}
    />
  );
}

/**
 * The viewer's agents as people at the top of the desktop sidebar: one row
 * each, summing that agent's conversations into a badge and a line.
 */
export function PersonifiedAgentsSection(props: PersonifiedAgentsSectionProps) {
  const [open, setOpen] = createSignal(true);
  const [expanded, setExpanded] = createSignal(false);

  const agents = createMemo(() => personifiedAgents(props.roster));
  const matching = createMemo(() => matchAgents(agents(), props.search));
  const folded = createMemo(() => foldAgents(matching(), expanded()));
  const byAgent = createMemo(() =>
    conversationsByAgent(props.conversations.map(conversationFact))
  );
  const conversationsOf = (agent: RosterAgent) => byAgent().get(agent.id) ?? [];

  // The row of the agent whose conversation is on screen reads as selected.
  const activeAgentId = () => {
    const active = props.conversations.find(
      (conversation) => conversation.id === props.activeConversationId
    );
    const botId = active ? conversationBotId(active) : undefined;
    return botId ? bareBotId(botId) : undefined;
  };
  const openAgent = (agent: RosterAgent, event: MouseEvent) => {
    const latestId = conversationsOf(agent)[0]?.id;
    const latest = props.conversations.find(
      (conversation) => conversation.id === latestId
    );
    props.onOpenAgent(agent, latest, event);
  };

  const searching = () => props.search.trim().length > 0;
  // Until the first load settles there is nothing to count or to match.
  const settled = () => !props.loading || agents().length > 0;
  // A search that matches no agent leaves the sidebar to its conversations.
  const hidden = () => searching() && settled() && matching().length === 0;

  return (
    <Show when={!hidden()}>
      <CollapsibleSection.Root
        open={open()}
        onOpenChange={setOpen}
        // Folded, the section is at most five rows and keeps its own height;
        // expanded, it scrolls inside a cap so the lists below stay reachable.
        class={cn(
          'flex min-h-0 flex-col',
          open() && expanded() ? 'max-h-[60%]' : 'shrink-0'
        )}
        data-personified-agents=""
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger class="flex-1">
            <span>{t('agentWork.agents')}</span>
            <Show when={settled() && !props.error}>
              <span class="text-ink-extra-muted tabular-nums">
                {matching().length}
              </span>
            </Show>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
          <div class="flex shrink-0 items-center gap-0.5 pr-1">
            <CollapsibleSection.Action
              aria-label={t('agentWork.newAgent')}
              tooltip={t('agentWork.newAgent')}
              onClick={props.onCreateAgent}
            >
              <PlusIcon class="size-4" />
            </CollapsibleSection.Action>
          </div>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content class="flex min-h-0 flex-col">
          <ViewSidebar.Nav
            class="min-h-0 shrink overflow-auto"
            aria-label={t('agentWork.yourAgents')}
            aria-busy={props.loading}
          >
            <Switch>
              <Match when={!settled()}>
                <PersonifiedAgentSkeleton />
              </Match>
              <Match when={props.error && agents().length === 0}>
                <p class="px-2 py-2 text-xs text-ink-muted">
                  {t('agentWork.agentsLoadFailed')}
                </p>
              </Match>
              <Match when={agents().length === 0}>
                <ViewSidebar.Item
                  class="h-auto gap-3 py-2"
                  onClick={props.onCreateAgent}
                  data-personified-agents-empty=""
                >
                  <span class="flex size-[42px] shrink-0 items-center justify-center rounded-full border border-dashed border-edge text-ink-extra-muted">
                    <PlusIcon class="size-4" />
                  </span>
                  <span class="min-w-0 truncate text-[13.5px] leading-[18px]">
                    {t('agentWork.createFirstAgent')}
                  </span>
                </ViewSidebar.Item>
              </Match>
              <Match when={true}>
                <Key each={folded().shown} by="id">
                  {(agent) => (
                    <AgentRow
                      agent={agent()}
                      conversations={conversationsOf(agent())}
                      availabilityLoading={props.availabilityLoading}
                      active={activeAgentId() === agent().id}
                      onOpen={(event) => openAgent(agent(), event)}
                    />
                  )}
                </Key>
                <Show when={matching().length > AGENT_ROW_LIMIT}>
                  <ViewSidebar.Item
                    aria-expanded={expanded()}
                    onClick={() => setExpanded((value) => !value)}
                    data-personified-agents-more=""
                  >
                    <span class="flex w-[42px] shrink-0 items-center justify-center text-ink-extra-muted">
                      <CaretDownIcon
                        class={cn(
                          'size-2.5 transition-[rotate] duration-200 motion-reduce:transition-none',
                          expanded() && 'rotate-180'
                        )}
                      />
                    </span>
                    <span class="min-w-0 truncate pl-1.5 text-[13.5px]">
                      <Show
                        when={expanded()}
                        fallback={t('agentWork.moreAgents', {
                          count: folded().hidden,
                        })}
                      >
                        {t('agentWork.fewerAgents')}
                      </Show>
                    </span>
                  </ViewSidebar.Item>
                </Show>
              </Match>
            </Switch>
          </ViewSidebar.Nav>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}
