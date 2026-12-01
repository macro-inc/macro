import { useAgentScreenHarnessId } from '@app/features/agent-screen/screen-user-action';
import {
  useDmAgentAccount,
  useTeamAgentStatus,
} from '@app/features/settings/primitives/team-agent-status';
import type { TeamAgent } from '@service-auth/team-agents';
import { t } from '@app/lib/i18n';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazy } from '@core/util/lazy';
import SidebarIcon from '@icon/system/regular/sidebar-simple.svg';
import XIcon from '@icon/system/regular/x.svg';
import { usePreference } from '@app/lib/preferences/use-preference';
import { createElementSize } from '@solid-primitives/resize-observer';
import { Button, cn } from '@ui';
import {
  createSignal,
  type JSX,
  type ParentProps,
  Show,
  Suspense,
} from 'solid-js';
import { parseTeammatePane, type TeammatePane } from '../core/panes';
import {
  TeammateSidebarStateProvider,
  useTeammateSidebar,
} from '../context/teammate-sidebar';
import { PaneLoading } from './panes/pane-states';

const TeammateSidebarBody = lazy(async () => ({
  default: (await import('./shared/teammate-sidebar-body')).TeammateSidebarBody,
}));
const MobileTeammateSidebar = lazy(async () => ({
  default: (await import('./mobile/teammate-sidebar')).MobileTeammateSidebar,
}));

/**
 * The agent teammate a conversation is a 1:1 DM with, from the team's
 * agents; undefined in any other conversation, or while they load.
 */
export function useDmTeammate(channelId: () => string) {
  const agentUserId = useDmAgentAccount(channelId);
  return useTeamAgentStatus(agentUserId).agent;
}

/** Below this pane width the sidebar covers the conversation instead. */
const DOCK_MIN_PANE_PX = 760;

/**
 * Owns the sidebar's state for a conversation, around its header and body.
 * Inert in every conversation but a 1:1 DM with an agent teammate.
 */
export function TeammateSidebarProvider(
  props: ParentProps<{
    channelId: string;
    /** The DM's agent teammate (`useDmTeammate`); undefined elsewhere. */
    teammate: TeamAgent | undefined;
  }>
) {
  const harnessId = useAgentScreenHarnessId(() => props.teammate?.userId);
  // Desktop remembers the choice; the phone sheet always starts closed.
  const [wideOpen, setWideOpen] = usePreference(
    'macro:pref:teammate-sidebar:open',
    { default: true }
  );
  const [sheetOpen, setSheetOpen] = createSignal(false);
  const [storedPane, setStoredPane] = usePreference<string>(
    'macro:pref:teammate-sidebar:pane',
    { default: 'tasks' }
  );

  return (
    <TeammateSidebarStateProvider
      value={{
        teammate: () => props.teammate,
        harnessId,
        channelId: () => props.channelId,
        isOpen: () => (isTouchDevice() ? sheetOpen() : wideOpen()),
        setOpen: (open) =>
          isTouchDevice() ? setSheetOpen(open) : setWideOpen(open),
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
    <Show when={sidebar?.teammate()}>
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
 * The conversation with the sidebar beside it on desktop: a column at the
 * right of a wide pane, over the conversation in a narrow one. On touch the
 * sidebar is a sheet. The conversation never remounts when it opens.
 */
export function TeammateSidebarFrame(props: { children: JSX.Element }) {
  const sidebar = useTeammateSidebar();
  const [frame, setFrame] = createSignal<HTMLElement>();
  const size = createElementSize(frame);
  const docked = () => (size.width ?? 0) >= DOCK_MIN_PANE_PX;

  return (
    <div
      ref={setFrame}
      data-teammate-sidebar-frame
      class="relative flex size-full min-h-0 min-w-0"
    >
      <div class="relative flex min-h-0 min-w-0 flex-1 flex-col">
        {props.children}
      </div>
      <Show when={sidebar?.teammate()}>
        {(agent) => (
          <Show
            when={!isTouchDevice()}
            fallback={
              <Suspense>
                <MobileTeammateSidebar agent={agent()} />
              </Suspense>
            }
          >
            <Show when={sidebar?.isOpen()}>
              <aside
                aria-label={t('teammateSidebar.label', {
                  name: agent().name,
                })}
                data-teammate-sidebar
                data-docked={docked() ? '' : undefined}
                class={cn(
                  'relative flex min-h-0 w-[min(360px,100%)] shrink-0 flex-col border-l border-edge-muted bg-surface',
                  !docked() && 'absolute inset-y-0 right-0 z-split-panel-chrome shadow-xl'
                )}
              >
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={t('teammateSidebar.hide')}
                  tooltip={t('teammateSidebar.hide')}
                  class="absolute top-2 right-2 z-10"
                  onClick={() => sidebar?.setOpen(false)}
                >
                  <XIcon class="size-4" />
                </Button>
                <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
                  <Suspense fallback={<PaneLoading />}>
                    <TeammateSidebarBody agent={agent()} />
                  </Suspense>
                </div>
              </aside>
            </Show>
          </Show>
        )}
      </Show>
    </div>
  );
}
