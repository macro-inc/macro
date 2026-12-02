import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { formatLocale, t } from '@app/lib/i18n';
import { useSessionActivity } from '@core/agent-session/session-activity';
import { UNNAMED_AGENT_SESSION_NAME } from '@entity/types/entity';
import { unreadFilterFn } from '@entity/utils/filter';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Key } from '@solid-primitives/keyed';
import { cn } from '@ui';
import { createMemo, createSignal, Match, Show, Switch } from 'solid-js';
import {
  PERSONIFIED_AGENT_ROW_HEIGHT,
  PersonifiedAgentRow,
} from '../../components/personified-agent/row';
import { PersonifiedAgentSkeleton } from '../../components/personified-agent/skeleton';
import {
  type AgentLook,
  type AgentPortrait,
  assignAgentPortraits,
  nextAgentPortrait,
} from '../../core/agent-portrait';
import { conversationState } from '../../core/conversation-state';
import {
  AGENT_ROW_LIMIT,
  AGENT_SCROLL_LIMIT,
  type AgentConversationFact,
  type AgentDmFact,
  type AgentPresence,
  type AgentUnavailability,
  agentDmLine,
  agentPresence,
  agentUnavailability,
  bareBotId,
  conversationsByAgent,
  dmsByAgent,
  foldAgents,
  matchAgents,
  orderAgentsByActivity,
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
  /** The look picked for an agent's generated portrait, when one was. */
  lookOf?: (agentId: string) => AgentLook | undefined;
  /** The viewer's direct messages with agents, for status and the line. */
  dms?: readonly AgentDmFact[];
  /** The direct message on screen, whose agent's row reads as selected. */
  activeDmChannelId?: string;
  /** Opens the agent's direct message. */
  onOpenAgent: (agent: RosterAgent) => void;
  onCreateAgent: () => void;
};

function conversationFact(
  conversation: AgentConversationEntity
): AgentConversationFact {
  // List rows name a session the server has not named yet with a placeholder.
  const named =
    conversation.type !== 'agent_session' ||
    conversation.name !== UNNAMED_AGENT_SESSION_NAME;

  return {
    id: conversation.id,
    botId: conversationBotId(conversation),
    state:
      conversation.type === 'agent_session'
        ? conversationState(conversation.status, conversation.turnState)
        : 'dormant',
    unread: unreadFilterFn(conversation),
    updatedAt: conversationTimestamp(conversation),
    title: named ? conversation.name : '',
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
  portrait: AgentPortrait;
  conversations: readonly AgentConversationFact[];
  dm: AgentDmFact | undefined;
  availabilityLoading: boolean;
  active: boolean;
  onOpen: () => void;
}) {
  const latest = () => props.conversations[0];
  const activity = useSessionActivity(() => latest()?.id);
  const unavailable = () =>
    agentUnavailability(props.agent, props.availabilityLoading);

  // An agent that cannot run says so. Otherwise its own newest words in its
  // direct message speak, or its newest conversation: the live line while
  // that one is running, else its title.
  const line = () => {
    const reason = unavailable();
    if (reason) return unavailabilityLabel(reason);

    const said = agentDmLine(props.dm, props.conversations);
    if (said) return said;

    const conversation = latest();
    if (!conversation)
      return props.dm?.working
        ? t('agentWork.rowWorking')
        : t('agentWork.noConversationsYet');

    const running =
      conversation.state === 'working' || conversation.state === 'starting';
    const live = running ? activity() : undefined;
    if (live) return live;
    if (conversation.title) return conversation.title;
    // A conversation just sent has no name yet.
    return running
      ? t('agentWork.agentStarting')
      : t('agentWork.untitledConversation');
  };
  const presence = () => agentPresence(props.conversations, props.dm);

  return (
    <PersonifiedAgentRow
      agentId={props.agent.id}
      name={props.agent.name}
      avatarUrl={props.agent.avatarUrl}
      portrait={props.portrait}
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
  const byAgent = createMemo(() =>
    conversationsByAgent(props.conversations.map(conversationFact))
  );
  // Most recently active first, so an agent just made or just used is on show.
  const dms = createMemo(() => dmsByAgent(props.dms ?? []));
  const ordered = createMemo(() =>
    orderAgentsByActivity(agents(), byAgent(), dms())
  );
  const matching = createMemo(() => matchAgents(ordered(), props.search));
  const folded = createMemo(() => foldAgents(matching(), expanded()));
  // Dealt over every agent, so a search never changes a face.
  const portraits = createMemo(() =>
    assignAgentPortraits(agents(), props.lookOf)
  );
  const portraitOf = (agent: RosterAgent) =>
    portraits().get(agent.id) ?? nextAgentPortrait(agents().length);
  // Expanded, every agent shows at its natural height and the sidebar scrolls
  // as a whole; only a long list scrolls inside itself, capped at a whole
  // number of rows so none is cut at rest.
  const scrollsInside = () =>
    expanded() && matching().length > AGENT_SCROLL_LIMIT;
  const scrollCap = () =>
    `calc(${AGENT_SCROLL_LIMIT} * ${PERSONIFIED_AGENT_ROW_HEIGHT}px + ${
      AGENT_SCROLL_LIMIT - 1
    } * var(--sidebar-row-gap))`;
  const conversationsOf = (agent: RosterAgent) => byAgent().get(agent.id) ?? [];

  // The row of the agent whose direct message or conversation is on screen
  // reads as selected.
  const activeAgentId = () => {
    const dm = (props.dms ?? []).find(
      (item) => item.channelId === props.activeDmChannelId
    );
    if (dm) return bareBotId(dm.botId);

    const active = props.conversations.find(
      (conversation) => conversation.id === props.activeConversationId
    );
    const botId = active ? conversationBotId(active) : undefined;
    return botId ? bareBotId(botId) : undefined;
  };

  const searching = () => props.search.trim().length > 0;
  // Until the first load settles there is nothing to count or to match.
  const settled = () => !props.loading || agents().length > 0;
  // A search that matches no agent leaves the sidebar to its conversations.
  const hidden = () =>
    searching() && settled() && !props.error && matching().length === 0;

  return (
    <Show when={!hidden()}>
      <CollapsibleSection.Root
        open={open()}
        onOpenChange={setOpen}
        // The section keeps its natural height, so expanding only ever
        // adds rows; the sidebar's content scrolls to reach the lists below.
        class="flex shrink-0 flex-col"
        data-personified-agents=""
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger class="flex-1">
            <span>{t('agentWork.agents')}</span>
            <Show when={settled() && !props.error}>
              <span class="text-ink-extra-muted tabular-nums">
                {new Intl.NumberFormat(formatLocale()).format(
                  matching().length
                )}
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
        <CollapsibleSection.Content class="flex flex-col gap-(--sidebar-row-gap)">
          <ViewSidebar.Nav
            class={cn(scrollsInside() && 'overflow-y-auto')}
            style={{ 'max-height': scrollsInside() ? scrollCap() : undefined }}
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
                      portrait={portraitOf(agent())}
                      conversations={conversationsOf(agent())}
                      dm={dms().get(agent().id)}
                      availabilityLoading={props.availabilityLoading}
                      active={activeAgentId() === agent().id}
                      onOpen={() => props.onOpenAgent(agent())}
                    />
                  )}
                </Key>
              </Match>
            </Switch>
          </ViewSidebar.Nav>
          {/* Outside the list, so it stays in reach when the list scrolls. */}
          <Show when={settled() && matching().length > AGENT_ROW_LIMIT}>
            <ViewSidebar.Item
              aria-expanded={expanded()}
              // Unfolded, the toggle stays at the bottom of the sidebar while
              // the agents scroll past it, so Show fewer is always in reach.
              class={cn(expanded() && 'sticky bottom-0 z-10 bg-panel')}
              onClick={(event) => {
                const folding = expanded();
                setExpanded(!folding);
                // Folding leaves the sidebar scrolled past rows that are gone;
                // bring the section back to the toggle.
                if (folding)
                  event.currentTarget.scrollIntoView({ block: 'nearest' });
              }}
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
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
    </Show>
  );
}
