import { t } from '@app/lib/i18n';
import XIcon from '@icon/system/regular/x.svg';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button, cn } from '@ui';
import { Show, Suspense } from 'solid-js';
import { useTeammateSidebarOrThrow } from '../context/teammate-sidebar';
import { PaneLoading } from './panes/pane-states';
import { TeammateSidebarBody } from './shared/teammate-sidebar-body';

/**
 * The sidebar on desktop: a column at the right of a wide pane, over the
 * conversation in a narrow one, with its own close button.
 */
export function DesktopTeammateSidebar(props: {
  agent: TeamAgent;
  docked: boolean;
}) {
  const sidebar = useTeammateSidebarOrThrow();

  return (
    <Show when={sidebar.isOpen()}>
      <aside
        aria-label={t('teammateSidebar.label', { name: props.agent.name })}
        data-teammate-sidebar
        data-docked={props.docked ? '' : undefined}
        class={cn(
          'relative flex min-h-0 w-[min(360px,100%)] shrink-0 flex-col border-l border-edge-muted bg-surface',
          !props.docked &&
            'absolute inset-y-0 right-0 z-split-panel-chrome shadow-xl'
        )}
      >
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label={t('teammateSidebar.hide')}
          tooltip={t('teammateSidebar.hide')}
          class="absolute top-2 right-2 z-10"
          onClick={() => sidebar.setOpen(false)}
        >
          <XIcon class="size-4" />
        </Button>
        <div class="flex min-h-0 flex-1 flex-col overflow-y-auto">
          <Suspense fallback={<PaneLoading />}>
            <TeammateSidebarBody agent={props.agent} />
          </Suspense>
        </div>
      </aside>
    </Show>
  );
}
