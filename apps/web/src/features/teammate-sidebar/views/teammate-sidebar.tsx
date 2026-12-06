import { useAgentScreenHarnessId } from '@app/features/agent-screen/screen-user-action';
import {
  useDmAgentAccount,
  useTeamAgentStatus,
} from '@app/features/settings/primitives/team-agent-status';
import { t } from '@app/lib/i18n';
import { usePreference } from '@app/lib/preferences/use-preference';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { Resize } from '@core/component/Resize';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import SidebarIcon from '@icon/system/regular/sidebar-simple.svg';
import { useIsTeamAdmin } from '@queries/team/teams';
import { prefetchTeammateOversight } from '@queries/team-agents/oversight';
import type { TeamAgent } from '@service-auth/team-agents';
import { createElementSize } from '@solid-primitives/resize-observer';
import { cn } from '@ui';
import {
  createEffect,
  createSignal,
  createUniqueId,
  type JSX,
  on,
  type ParentProps,
  Show,
} from 'solid-js';
import {
  type TeammateDraft,
  TeammateSidebarStateProvider,
  teammateSubject,
  useTeammateSidebar,
} from '../context/teammate-sidebar';
import { currentCostMonth } from '../core/costs';
import { CONVERSATION_MIN_PX, DOCK_MIN_PANE_PX } from '../core/layout';
import { parseTeammatePane, type TeammatePane } from '../core/panes';
import { TeammateSidebarPanel } from '../teammate-sidebar-panel';

/**
 * The agent teammate a conversation is a 1:1 DM with, from the team's
 * agents; undefined in any other conversation, or while they load.
 */
export function useDmTeammate(channelId: () => string) {
  const agentUserId = useDmAgentAccount(channelId);
  return useTeamAgentStatus(agentUserId).agent;
}

/** The left sidebar's gutter: a 1px divider that drags. */
const RESIZE_GUTTER_PX = 1;

/**
 * Owns the sidebar's state for a conversation, around its header and body.
 * Inert in every conversation but a 1:1 DM with an agent teammate.
 */
export function TeammateSidebarProvider(
  props: ParentProps<{
    channelId: string;
    /** The DM's agent teammate (`useDmTeammate`); undefined elsewhere. */
    teammate: TeamAgent | undefined;
    /** The teammate the agent creator is inviting, before it exists. */
    draft?: TeammateDraft;
  }>
) {
  const harnessId = useAgentScreenHarnessId(() => props.teammate?.userId);
  const isTeamAdmin = useIsTeamAdmin();
  // Each pane opens on data: its owner-only reads start as the DM opens.
  createEffect(
    on(
      () =>
        props.teammate && isTeamAdmin(props.teammate.teamId)
          ? props.teammate.userId
          : undefined,
      (agentUserId) => {
        if (agentUserId)
          prefetchTeammateOversight(agentUserId, currentCostMonth(new Date()));
      }
    )
  );
  // Desktop remembers the choice; the phone sheet always starts closed.
  const [wideOpen, setWideOpen] = usePreference(
    'macro:pref:teammate-sidebar:open',
    { default: true }
  );
  const [sheetOpen, setSheetOpen] = createSignal(false);
  // A narrow pane can't dock the sidebar, so it covers the conversation:
  // there it waits to be asked for.
  const [narrow, setNarrow] = createSignal(false);
  const [narrowOpen, setNarrowOpen] = createSignal(false);
  const deskOpen = () => (narrow() ? narrowOpen() : wideOpen());
  const setDeskOpen = (open: boolean) =>
    narrow() ? setNarrowOpen(open) : setWideOpen(open);
  const [storedPane, setStoredPane] = usePreference<string>(
    'macro:pref:teammate-sidebar:pane',
    { default: 'tasks' }
  );

  return (
    <TeammateSidebarStateProvider
      value={{
        teammate: () => props.teammate,
        draft: () => props.draft,
        harnessId,
        channelId: () => props.channelId,
        isOpen: () => (isTouchDevice() ? sheetOpen() : deskOpen()),
        setOpen: (open) =>
          isTouchDevice() ? setSheetOpen(open) : setDeskOpen(open),
        setNarrow: (next) => {
          if (next !== narrow()) setNarrowOpen(false);
          setNarrow(next);
        },
        pane: () => parseTeammatePane(storedPane()),
        setPane: (pane: TeammatePane) => setStoredPane(pane),
      }}
    >
      {props.children}
    </TeammateSidebarStateProvider>
  );
}

/** Shows or hides the sidebar, in the DM's header; nothing elsewhere. */
export function TeammateSidebarToggle(props: { grouped?: boolean }) {
  const sidebar = useTeammateSidebar();

  return (
    <Show when={teammateSubject(sidebar)}>
      <HeaderActionButton
        grouped={props.grouped}
        size={props.grouped ? 'icon-sm' : 'icon-md'}
        label={
          sidebar?.isOpen()
            ? t('teammateSidebar.hide')
            : t('teammateSidebar.show')
        }
        tooltip={
          sidebar?.isOpen()
            ? t('teammateSidebar.hide')
            : t('teammateSidebar.show')
        }
        onClick={() => sidebar?.setOpen(!sidebar.isOpen())}
        icon={
          <SidebarIcon
            aria-hidden="true"
            class={cn(
              'pointer-events-none size-4 shrink-0 rotate-180 touch:size-6',
              sidebar?.isOpen() && 'text-accent'
            )}
          />
        }
      />
    </Show>
  );
}

/**
 * The conversation with the sidebar beside it on desktop: a resizable panel
 * at the right of a wide pane, as the left sidebar is, or over the
 * conversation in a narrow one. On touch the sidebar is a sheet. The
 * conversation never remounts when it opens.
 */
export function TeammateSidebarFrame(props: { children: JSX.Element }) {
  const sidebar = useTeammateSidebar();
  const zoneId = createUniqueId();
  const [frame, setFrame] = createSignal<HTMLElement>();
  const size = createElementSize(frame);
  const docked = () => (size.width ?? 0) >= DOCK_MIN_PANE_PX;
  // The measured width is the DOM's; until it is known, nothing is narrow.
  createEffect(() => sidebar?.setNarrow(!!size.width && !docked()));

  return (
    <div
      ref={setFrame}
      data-teammate-sidebar-frame
      class="relative size-full min-h-0 min-w-0"
    >
      <Resize.Zone direction="horizontal" gutter={RESIZE_GUTTER_PX}>
        <Resize.Panel
          id={`${zoneId}-conversation`}
          index={0}
          minSize={CONVERSATION_MIN_PX}
        >
          <div class="relative flex size-full min-h-0 min-w-0 flex-col">
            {props.children}
          </div>
        </Resize.Panel>
        <Show when={teammateSubject(sidebar)}>
          {(subject) => (
            <TeammateSidebarPanel
              subject={subject()}
              zoneId={zoneId}
              docked={docked()}
              paneWidth={size.width ?? 0}
            />
          )}
        </Show>
      </Resize.Zone>
    </div>
  );
}
