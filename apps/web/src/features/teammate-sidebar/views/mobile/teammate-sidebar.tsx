import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import type { TeamAgent } from '@service-auth/team-agents';
import { Suspense } from 'solid-js';
import { useTeammateSidebarOrThrow } from '../../context/teammate-sidebar';
import { PaneLoading } from '../panes/pane-states';
import { TeammateSidebarBody } from '../shared/teammate-sidebar-body';

/**
 * The sidebar on touch: a bottom sheet over the conversation, tall enough
 * for a pane, dismissed by drag, the scrim or Back.
 */
export function MobileTeammateSidebar(props: { agent: TeamAgent }) {
  const sidebar = useTeammateSidebarOrThrow();

  return (
    <MobileDrawer
      side="bottom"
      open={sidebar.isOpen()}
      onOpenChange={sidebar.setOpen}
      preventScroll={false}
      preventScrollbarShift={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={t('teammateSidebar.label', { name: props.agent.name })}
          targetHeight={88}
        >
          <MobileDrawer.Handle />
          <MobileDrawer.ScrollBody>
            <Suspense fallback={<PaneLoading />}>
              <TeammateSidebarBody agent={props.agent} />
            </Suspense>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
