// Rows, badge, fold and states follow the personified agents list of
// #12978, here over the viewer's owned agent teammates (Macro mates).
import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { AgentFaceAvatar } from '@app/features/agent-creator/components/agent-face-avatar';
import { dismissSidebarAgentDraft } from '@app/features/agent-creator/leave-agent-creator';
import {
  type AgentDraft,
  agentDrafts,
  dismissAgentDraft,
  forgetAgentDraft,
  openAgentDraftId,
} from '@app/features/agent-creator/primitives/agent-drafts';
import { WorkingDots } from '@app/features/block-agent/ui/WorkingDots';
import { notRunningLabel } from '@app/features/settings/core/team-agent-setup';
import { useCanInviteAgents } from '@app/features/settings/primitives/can-invite-agents';
import {
  RemoveTeamAgentDialog,
  RemoveTeamAgentMenuItem,
} from '@app/features/settings/views/remove-team-agent';
import { formatLocale, t } from '@app/lib/i18n';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { UserIcon } from '@core/component/UserIcon';
import { useChannelDirectory } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { agentInitial } from '@core/user/agent-initial';
import { fireAndForget } from '@core/util/fireAndForget';
import { openTeamAgentDirectMessage } from '@core/util/open-team-agent-direct-message';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import XIcon from '@icon/system/regular/x.svg';
import { queryReadyGate } from '@queries/gate';
import { getTypingUsers } from '@queries/messages/typing';
import { useIsTeamAdmin } from '@queries/team/teams';
import {
  resolveAgentOwnerId,
  type TeamOwnership,
} from '@queries/team-agents/agent-owner';
import {
  useAgentTeammatesEnabled,
  useCurrentTeamAgents,
} from '@queries/team-agents/current-team-agents';
import type { TeamAgent } from '@service-auth/team-agents';
import { Key } from '@solid-primitives/keyed';
import { cn, Dropdown, pressHandlers } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createEffect,
  createMemo,
  createSignal,
  For,
  Match,
  Show,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { useChannelsView } from '../channels-view-context';
import {
  foldTeammates,
  matchTeammates,
  ownedTeammates,
  TEAMMATE_ROW_LIMIT,
  type TeammateDm,
  type TeammatePresence,
  type TeammateRow,
  teammateFaceDimmed,
  teammateListState,
  teammateRows,
  teammateSectionState,
} from '../core/teammate-agents';
import { dmPartnerId } from '../core/teammate-dms';
import { macroMatesRevealRequest } from '../primitives/macro-mates-reveal';

function presenceLabel(presence: TeammatePresence): string {
  return match(presence)
    .with('working', () => t('teamAgents.railWorking'))
    .with('waiting', () => t('teamAgents.railWaiting'))
    .with('online', () => t('teamAgents.railOnline'))
    .with('settingUp', () => notRunningLabel('setting_up'))
    .with('setupFailed', () => notRunningLabel('setup_failed'))
    .with('offline', () => notRunningLabel('offline'))
    .with('noComputer', () => t('teamAgents.railNoComputer'))
    .exhaustive();
}

function epoch(value: string | null | undefined): number | undefined {
  if (!value) return undefined;
  const at = Date.parse(value);
  return Number.isFinite(at) ? at : undefined;
}

function PresenceBadge(props: { presence: TeammatePresence }) {
  return (
    <span
      aria-hidden="true"
      data-teammate-presence-badge={props.presence}
      class="absolute -right-0.5 -bottom-0.5 flex size-[18px] items-center justify-center rounded-full bg-control-raised ring-2 ring-panel"
    >
      <Switch
        fallback={
          <span class="size-2 rounded-full border-[1.5px] border-ink/20" />
        }
      >
        <Match when={props.presence === 'working'}>
          <WorkingDots />
        </Match>
        <Match when={props.presence === 'waiting'}>
          <span class="size-2 rounded-full bg-warning" />
        </Match>
        <Match when={props.presence === 'online'}>
          <span class="size-2 rounded-full bg-success" />
        </Match>
        <Match when={props.presence === 'setupFailed'}>
          <span class="size-2 rounded-full bg-failure" />
        </Match>
      </Switch>
    </span>
  );
}

/**
 * A row's ⋯, in its trailing lane: shown on hover or focus, and always on
 * touch, as the Chat sidebar's label rows show theirs.
 */
function TeammateRowMenu(props: { name: string; onRemove: () => void }) {
  return (
    <span class="absolute top-1/2 right-(--sidebar-action-inset) flex -translate-y-1/2">
      <Dropdown placement="bottom-end">
        <Dropdown.Trigger
          as={ViewSidebar.Control}
          variant="ghost"
          size="icon-sm"
          aria-label={t('teamAgents.railActionsFor', { name: props.name })}
          tooltip={t('teamAgents.railActionsFor', { name: props.name })}
          class="opacity-0 transition-opacity group-hover/teammate-row:opacity-100 group-focus-within/teammate-row:opacity-100 focus-visible:opacity-100 data-expanded:opacity-100 touch:opacity-100"
        >
          <DotsThreeIcon class="size-3.5 touch:size-4" />
        </Dropdown.Trigger>
        <Dropdown.Content class="min-w-44 max-w-64">
          <Dropdown.Group>
            <RemoveTeamAgentMenuItem onSelect={props.onRemove} />
          </Dropdown.Group>
        </Dropdown.Content>
      </Dropdown>
    </span>
  );
}

function TeammateAgentRow(props: {
  row: TeammateRow;
  active: boolean;
  onOpen: () => void;
  /** Owners and admins: asks before removing the teammate. */
  onRemove?: () => void;
}) {
  const dimmed = () => teammateFaceDimmed(props.row.presence);
  return (
    <ViewSidebar.Item
      as="div"
      active={props.active}
      class={cn(
        'group/teammate-row relative h-[58px] items-center gap-3 py-2 text-ink touch:h-16',
        props.onRemove && 'pr-9 touch:pr-12'
      )}
      data-teammate-agent={props.row.agent.userId}
      data-presence={props.row.presence}
    >
      <button
        type="button"
        class="absolute inset-0 rounded-lg outline-none focus-visible:outline-2 focus-visible:outline-accent"
        aria-label={props.row.agent.name}
        aria-description={`${presenceLabel(props.row.presence)}, ${props.row.line}`}
        aria-current={props.active ? 'page' : undefined}
        {...pressHandlers(() => props.onOpen())}
      />
      <span class="pointer-events-none relative block size-[42px] shrink-0">
        <span
          class={cn(
            'block size-full overflow-hidden rounded-full',
            dimmed() && 'opacity-40 grayscale'
          )}
        >
          <UserIcon
            id={props.row.agent.userId}
            name={props.row.agent.name}
            size="fill"
            suppressClick
            showTooltip={false}
          />
        </span>
        <PresenceBadge presence={props.row.presence} />
      </span>
      <span class="pointer-events-none relative flex min-w-0 flex-1 flex-col gap-1">
        <span class="min-w-0 truncate text-[15px] leading-5 font-medium text-ink">
          {props.row.agent.name}
        </span>
        <span class="min-w-0 truncate text-[13.5px] leading-[18px] text-ink-muted">
          {props.row.line}
        </span>
      </span>
      <Show when={props.onRemove}>
        {(remove) => (
          <TeammateRowMenu name={props.row.agent.name} onRemove={remove()} />
        )}
      </Show>
    </ViewSidebar.Item>
  );
}

/** An agent being invited: its face and its name as typed so far. */
function AgentDraftRow(props: {
  draft: AgentDraft;
  active: boolean;
  onOpen: () => void;
  onDismiss: () => void;
}) {
  const name = () => props.draft.name.trim() || t('agentCreator.newAgent');
  return (
    <ViewSidebar.Item
      as="div"
      active={props.active}
      class="group/teammate-row relative h-[58px] items-center gap-3 py-2 text-ink touch:h-16"
      data-agent-draft={props.draft.id}
    >
      <button
        type="button"
        class="absolute inset-0 rounded-lg outline-none focus-visible:outline-2 focus-visible:outline-accent"
        aria-label={name()}
        aria-description={t('teamAgents.railDraft')}
        aria-current={props.active ? 'page' : undefined}
        {...pressHandlers(() => props.onOpen())}
      />
      <span class="pointer-events-none relative block size-[42px] shrink-0">
        <AgentFaceAvatar
          face={props.draft.face}
          initial={agentInitial(name())}
        />
      </span>
      <span class="pointer-events-none relative flex min-w-0 flex-1 flex-col gap-1">
        <span class="min-w-0 truncate text-[15px] leading-5 font-medium text-ink">
          {name()}
        </span>
        <span class="min-w-0 truncate text-[13.5px] leading-[18px] text-ink-muted">
          {t('teamAgents.railDraft')}
        </span>
      </span>
      {/* Until Add, dismissing ends the draft at once (an added one has no X). */}
      <Show when={!props.draft.channelId}>
        <span class="absolute top-1/2 right-(--sidebar-action-inset) flex -translate-y-1/2">
          <ViewSidebar.Control
            aria-label={t('teamAgents.railDismissDraft', { name: name() })}
            tooltip={t('teamAgents.railDismissDraft', { name: name() })}
            class={cn(
              'transition-opacity group-hover/teammate-row:opacity-100 group-focus-within/teammate-row:opacity-100 focus-visible:opacity-100 touch:opacity-100',
              props.active ? 'opacity-100' : 'opacity-0'
            )}
            onClick={() => props.onDismiss()}
          >
            <XIcon class="size-3.5 touch:size-4" />
          </ViewSidebar.Control>
        </span>
      </Show>
    </ViewSidebar.Item>
  );
}

function TeammateSkeleton() {
  return (
    <Skeleton.Root label={t('teamAgents.railLoading')} class="shrink-0">
      <For each={[0, 1]}>
        {() => (
          <div class="flex min-w-0 items-center gap-3 px-(--sidebar-item-inset) py-2">
            <Skeleton.Box radius="lg" class="size-[42px]" />
            <span class="flex min-w-0 flex-1 flex-col">
              <Skeleton.Line size="sm" width="2/5" />
              <Skeleton.Line size="xs" width="4/5" />
            </span>
          </div>
        )}
      </For>
    </Skeleton.Root>
  );
}

export type MacroMatesSectionProps = {
  search: string;
  /** The DM on screen, whose teammate's row reads as selected. */
  activeChannelId?: string;
  /** Shows a teammate's DM. */
  onOpenChannel: (channelId: string) => void;
  /** Opens the agent creator. */
  onInvite: () => void;
  /** Dismisses an unsaved draft row (leaves the draft route when active). */
  onDismissDraft?: (draftId: string) => void;
  /** Opens the DM with a teammate that has none yet. */
  onOpenTeammate: (agentUserId: string) => void;
};

/**
 * Chat's Macro mates section: the viewer's owned agent teammates, as people:
 * face with a status badge, name, and what they are doing or last said. A row
 * opens the teammate's DM; + opens the agent creator. Chat's DM lists leave
 * these DMs out (`listedInChat`), so each is listed once.
 */
export function MacroMatesSection(props: MacroMatesSectionProps) {
  const {
    enabled,
    team,
    query: agentsQuery,
    agents: teamAgents,
  } = useCurrentTeamAgents();
  const directory = useChannelDirectory();
  const viewerId = useUserId();
  const isAdmin = useIsTeamAdmin();
  const canInvite = useCanInviteAgents(() => isAdmin());
  const [open, setOpen] = createSignal(true);
  const [expanded, setExpanded] = createSignal(false);
  // The teammate whose removal is being confirmed. Its DM, if open, stays.
  const [toRemove, setToRemove] = createSignal<TeamAgent>();

  const teamOwnership = createMemo<TeamOwnership | undefined>(() => {
    if (!enabled() || !queryReadyGate(team)) return undefined;
    const data = team.data;
    if (!data) return undefined;
    return {
      ownerId: data.team.owner_id,
      memberIds: new Set(data.members.map((member) => member.user_id)),
    };
  });

  const ownedAgents = createMemo(() => {
    const ownership = teamOwnership();
    return ownedTeammates(teamAgents(), viewerId(), (agent) =>
      resolveAgentOwnerId(agent, ownership)
    );
  });

  // One pass over the joined channels: each owned teammate's 1:1 DM with the viewer.
  const dms = createMemo(() => {
    const viewer = viewerId();
    const agentIds = new Set(ownedAgents().map((agent) => agent.userId));
    const found = new Map<string, TeammateDm>();
    if (!viewer || agentIds.size === 0) return found;
    for (const channel of directory.channels()) {
      const other = dmPartnerId(
        {
          channelType: channel.channelType,
          participantIds: channel.participants
            .filter(({ leftAt }) => leftAt === null)
            .map(({ userId }) => userId),
        },
        viewer
      );
      if (!other || !agentIds.has(other) || found.has(other)) continue;
      const message = channel.latestMessage;
      const shown = message && !message.deletedAt ? message : undefined;
      found.set(other, {
        channelId: channel.id,
        typing: getTypingUsers({ type: 'channel', id: channel.id }).has(other),
        // The DM on screen is being read, whatever the directory last heard.
        viewedAt:
          props.activeChannelId === channel.id
            ? Number.POSITIVE_INFINITY
            : epoch(channel.viewedAt),
        latest: shown && {
          text: shown.content,
          at: epoch(shown.createdAt) ?? 0,
          fromAgent: shown.senderId === other,
        },
      });
    }
    return found;
  });

  const rows = createMemo(() =>
    teammateRows(
      ownedAgents(),
      (agent) => dms().get(agent.userId),
      presenceLabel
    )
  );
  const matching = createMemo(() => matchTeammates(rows(), props.search));

  // The agents being invited in this tab, above the teammates. An added one
  // keeps its row, now opening its DM, until a teammate's row has that DM.
  const listedDms = () =>
    new Set(rows().flatMap((row) => (row.dm ? [row.dm.channelId] : [])));
  createEffect(() => {
    const listed = listedDms();
    for (const draft of agentDrafts()) {
      if (draft.channelId && listed.has(draft.channelId))
        forgetAgentDraft(draft.id);
    }
  });
  const drafts = createMemo(() => {
    if (!enabled() || props.search.trim()) return [];
    const listed = listedDms();
    return agentDrafts().filter(
      (draft) => !draft.channelId || !listed.has(draft.channelId)
    );
  });
  const folded = () => foldTeammates(matching(), expanded());

  const listState = () =>
    teammateListState(
      {
        status: team.status,
        hasTeam: queryReadyGate(team) && !!team.data?.team.id,
      },
      agentsQuery.status
    );
  const sectionState = () => {
    if (!enabled()) return 'hidden';
    return teammateSectionState({
      enabled: true,
      listState: listState(),
      searching: props.search.trim().length > 0,
      rowCount: rows().length,
      matchingCount: matching().length,
      draftCount: drafts().length,
      canInvite: canInvite(),
    });
  };
  const loading = () => sectionState() === 'loading';
  const failed = () => sectionState() === 'failed';

  const openRow = (row: TeammateRow) => {
    if (row.dm) props.onOpenChannel(row.dm.channelId);
    else props.onOpenTeammate(row.agent.userId);
  };
  const invite = () => props.onInvite();

  // Agents' "Go to Chat" asks for this section: open it and bring it on
  // screen once, then forget the request.
  const reveal = (element: HTMLElement) => {
    createEffect(() => {
      if (!macroMatesRevealRequest.pending()) return;
      macroMatesRevealRequest.clear();
      setOpen(true);
      requestAnimationFrame(() => element.scrollIntoView({ block: 'nearest' }));
    });
  };

  return (
    <Show when={sectionState() !== 'hidden'}>
      <CollapsibleSection.Root
        open={open()}
        onOpenChange={setOpen}
        ref={reveal}
        class="flex shrink-0 flex-col"
        data-teammate-agents=""
        data-macro-mates=""
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger class="flex-1">
            <span>{t('channelSections.macroMates')}</span>
            <Show when={!loading() && !failed()}>
              <span class="text-ink-extra-muted tabular-nums">
                {new Intl.NumberFormat(formatLocale()).format(
                  matching().length +
                    // An agent not added yet isn't one of the team's.
                    drafts().filter((draft) => draft.channelId).length
                )}
              </span>
            </Show>
            <CollapsibleSection.Indicator />
          </CollapsibleSection.Trigger>
          <Show when={canInvite()}>
            <div class="flex shrink-0 items-center gap-0.5 pr-1">
              <CollapsibleSection.Action
                aria-label={t('teamAgents.railInviteAgent')}
                tooltip={t('teamAgents.railInviteAgent')}
                onClick={invite}
              >
                <PlusIcon class="size-4" />
              </CollapsibleSection.Action>
            </div>
          </Show>
        </CollapsibleSection.Header>
        <CollapsibleSection.Content class="flex flex-col gap-(--sidebar-row-gap)">
          <ViewSidebar.Nav
            aria-label={t('channelSections.macroMates')}
            aria-busy={loading()}
          >
            <For each={drafts()}>
              {(draft) => (
                <AgentDraftRow
                  draft={draft}
                  active={
                    props.activeChannelId === draft.id ||
                    (!!draft.channelId &&
                      props.activeChannelId === draft.channelId)
                  }
                  onOpen={() =>
                    props.onOpenChannel(draft.channelId ?? draft.id)
                  }
                  onDismiss={() =>
                    props.onDismissDraft
                      ? props.onDismissDraft(draft.id)
                      : dismissAgentDraft(draft.id)
                  }
                />
              )}
            </For>
            <Switch>
              <Match when={loading()}>
                <TeammateSkeleton />
              </Match>
              <Match when={failed()}>
                <p class="px-2 py-2 text-xs text-ink-muted">
                  {t('teamAgents.railLoadFailed')}
                </p>
              </Match>
              <Match when={sectionState() === 'empty'}>
                <ViewSidebar.Item
                  class="h-auto gap-3 py-2"
                  onClick={invite}
                  data-teammate-agents-empty=""
                >
                  <span class="flex size-[42px] shrink-0 items-center justify-center rounded-full border border-dashed border-edge text-ink-extra-muted">
                    <PlusIcon class="size-4" />
                  </span>
                  <span class="min-w-0 truncate text-[13.5px] leading-[18px]">
                    {t('teamAgents.railInviteFirstAgent')}
                  </span>
                </ViewSidebar.Item>
              </Match>
              <Match when={true}>
                <Key each={folded().shown} by={(row) => row.agent.userId}>
                  {(row) => (
                    <TeammateAgentRow
                      row={row()}
                      active={
                        !!row().dm &&
                        props.activeChannelId === row().dm?.channelId
                      }
                      onOpen={() => openRow(row())}
                      onRemove={
                        isAdmin(row().agent.teamId)
                          ? () => setToRemove(row().agent)
                          : undefined
                      }
                    />
                  )}
                </Key>
              </Match>
            </Switch>
          </ViewSidebar.Nav>
          <Show when={!loading() && matching().length > TEAMMATE_ROW_LIMIT}>
            <ViewSidebar.Item
              aria-expanded={expanded()}
              onClick={() => setExpanded(!expanded())}
              data-teammate-agents-more=""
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
                  fallback={t('teamAgents.railMore', {
                    count: folded().hidden,
                  })}
                >
                  {t('teamAgents.railFewer')}
                </Show>
              </span>
            </ViewSidebar.Item>
          </Show>
        </CollapsibleSection.Content>
      </CollapsibleSection.Root>
      <RemoveTeamAgentDialog
        agent={toRemove()}
        onClose={() => setToRemove(undefined)}
      />
    </Show>
  );
}

/**
 * The Macro mates section as Chat shows it: a row opens the teammate's DM as
 * Chat's selected conversation (on its own page where Chat has no room for
 * one), and + opens the agent creator there.
 */
export function ChannelsMacroMatesSection(props: { class?: string }) {
  const enabled = useAgentTeammatesEnabled();
  const { selectedChannel, setSelectedChannel } = useChannelsView();
  const layout = useSplitLayout();
  const open = (channelId: string) => {
    if (
      setSelectedChannel(
        { type: 'channel', id: channelId },
        { focusComposer: true }
      )
    )
      return;
    layout.openWithSplit(
      { type: 'channel', id: channelId },
      { referredFrom: 'channels' }
    );
  };
  return (
    <Show when={enabled()}>
      <div class={props.class}>
        <MacroMatesSection
          search=""
          activeChannelId={selectedChannel()?.id}
          onOpenChannel={open}
          onInvite={() => open(openAgentDraftId())}
          onDismissDraft={(draftId) =>
            dismissSidebarAgentDraft({
              draftId,
              displayedChannelId: () => selectedChannel()?.id,
              dismissDraft: dismissAgentDraft,
              leaveAgents: () => setSelectedChannel(undefined),
            })
          }
          onOpenTeammate={(agentUserId) =>
            fireAndForget(
              openTeamAgentDirectMessage(agentUserId, (content) => {
                if (content.type === 'channel') open(content.id);
              }),
              'channels-view.macro-mate-dm'
            )
          }
        />
      </div>
    </Show>
  );
}
