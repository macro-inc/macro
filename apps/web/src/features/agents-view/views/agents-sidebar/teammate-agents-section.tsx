// Rows, badge, fold and states follow the personified agents list of
// #12978, here over the team's agent teammates.
import { CollapsibleSection, ViewSidebar } from '@app/components/view-shell';
import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { AgentFaceAvatar } from '@app/features/agent-creator/components/agent-face-avatar';
import {
  type AgentDraft,
  agentDrafts,
  dismissAgentDraft,
  forgetAgentDraft,
} from '@app/features/agent-creator/primitives/agent-drafts';
import { WorkingDots } from '@app/features/block-agent/ui/WorkingDots';
import { notRunningLabel } from '@app/features/settings/core/team-agent-setup';
import { useCanInviteAgents } from '@app/features/settings/primitives/can-invite-agents';
import {
  RemoveTeamAgentDialog,
  RemoveTeamAgentMenuItem,
} from '@app/features/settings/views/remove-team-agent';
import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { formatLocale, t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import { enableAgentTeammates } from '@core/constant/featureFlags';
import { useChannelDirectory } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import { agentInitial } from '@core/user/agent-initial';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import XIcon from '@icon/system/regular/x.svg';
import { getTypingUsers } from '@queries/messages/typing';
import { useCurrentTeamQuery, useIsTeamAdmin } from '@queries/team/teams';
import { useTeamAgentsQuery } from '@queries/team-agents/team-agents';
import type { TeamAgent } from '@service-auth/team-agents';
import { Key } from '@solid-primitives/keyed';
import { cn, Dropdown, pressHandlers } from '@ui';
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
import {
  foldTeammates,
  matchTeammates,
  TEAMMATE_ROW_LIMIT,
  type TeammateDm,
  type TeammatePresence,
  type TeammateRow,
  teammateFaceDimmed,
  teammateListState,
  teammateRows,
} from '../../core/teammate-agents';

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
        <Dropdown.Content class="min-w-44">
          <RemoveTeamAgentMenuItem onSelect={props.onRemove} />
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
            class="opacity-0 transition-opacity group-hover/teammate-row:opacity-100 group-focus-within/teammate-row:opacity-100 focus-visible:opacity-100 touch:opacity-100"
            onClick={() => dismissAgentDraft(props.draft.id)}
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
    <ListSkeleton.Root label={t('teamAgents.railLoading')} class="shrink-0">
      <For each={[0, 1]}>
        {() => (
          <ListSkeleton.Row class="h-auto gap-3 py-2">
            <ListSkeleton.Bar class="size-[42px] shrink-0" />
            <span class="flex min-w-0 flex-1 flex-col gap-2.5">
              <ListSkeleton.Bar class="h-3 w-2/5" />
              <ListSkeleton.Bar class="h-2.5 w-4/5" />
            </span>
          </ListSkeleton.Row>
        )}
      </For>
    </ListSkeleton.Root>
  );
}

export type TeammateAgentsSectionProps = {
  search: string;
  /** The DM on screen, whose teammate's row reads as selected. */
  activeChannelId?: string;
  /** Shows a teammate's DM. */
  onOpenChannel: (channelId: string) => void;
  /** Opens the agent creator. */
  onInvite: () => void;
  /** Opens the DM with a teammate that has none yet. */
  onOpenTeammate: (agentUserId: string) => void;
};

/**
 * Whether the viewer invites agents from the teammates section's +, so a
 * second create control beside it would compete with it.
 */
export function useInvitesTeammates(): () => boolean {
  const flag = useFeatureFlag(enableAgentTeammates);
  const isAdmin = useIsTeamAdmin();
  const canInvite = useCanInviteAgents(() => isAdmin());
  return () => !flag().loading && flag().enabled && canInvite();
}

/**
 * The team's agent teammates at the top of the Agents sidebar, as people:
 * face with a status badge, name, and what they are doing or last said. A row
 * opens the teammate's DM; + opens the agent creator.
 */
export function TeammateAgentsSection(props: TeammateAgentsSectionProps) {
  const flag = useFeatureFlag(enableAgentTeammates);
  const enabled = () => !flag().loading && flag().enabled;
  const team = useCurrentTeamQuery(enabled);
  // The last team read, kept through a failed refresh.
  const teamId = () => team.data?.team.id ?? '';
  const agents = useTeamAgentsQuery(teamId, enabled);
  const directory = useChannelDirectory();
  const viewerId = useUserId();
  const isAdmin = useIsTeamAdmin();
  const canInvite = useCanInviteAgents(() => isAdmin());
  const [open, setOpen] = createSignal(true);
  const [expanded, setExpanded] = createSignal(false);
  // The teammate whose removal is being confirmed. Its DM, if open, stays.
  const [toRemove, setToRemove] = createSignal<TeamAgent>();

  const teamAgents = () =>
    enabled() && agents.isSuccess ? agents.data.agents : [];

  // One pass over the joined channels: each teammate's 1:1 DM with the viewer.
  const dms = createMemo(() => {
    const viewer = viewerId();
    const agentIds = new Set(teamAgents().map((agent) => agent.userId));
    const found = new Map<string, TeammateDm>();
    if (!viewer || agentIds.size === 0) return found;
    for (const channel of directory.channels()) {
      if (channel.channelType !== 'direct_message') continue;
      const members = channel.participants.filter(
        ({ leftAt }) => leftAt === null
      );
      if (members.length !== 2) continue;
      const other = members.find(({ userId }) => userId !== viewer)?.userId;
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
      teamAgents(),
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
      { status: team.status, hasTeam: teamId() !== '' },
      agents.status
    );
  const loading = () => enabled() && listState() === 'loading';
  const failed = () => listState() === 'failed' && rows().length === 0;
  const searching = () => props.search.trim().length > 0;
  // Hidden for teams without teammates the viewer can't invite, and for a
  // search no teammate matches.
  const shown = () => {
    if (!enabled()) return false;
    if (loading() || failed()) return !searching();
    if (searching()) return matching().length > 0;
    return rows().length > 0 || drafts().length > 0 || canInvite();
  };

  const openRow = (row: TeammateRow) => {
    if (row.dm) props.onOpenChannel(row.dm.channelId);
    else props.onOpenTeammate(row.agent.userId);
  };
  const invite = () => props.onInvite();

  return (
    <Show when={shown()}>
      <CollapsibleSection.Root
        open={open()}
        onOpenChange={setOpen}
        class="flex shrink-0 flex-col"
        data-teammate-agents=""
      >
        <CollapsibleSection.Header>
          <CollapsibleSection.Trigger class="flex-1">
            <span>{t('teamAgents.railAgents')}</span>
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
            aria-label={t('teamAgents.railYourAgents')}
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
              <Match when={rows().length === 0 && drafts().length === 0}>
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
