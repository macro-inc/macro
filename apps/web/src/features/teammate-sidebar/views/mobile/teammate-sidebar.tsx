import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { Suspense } from 'solid-js';
import {
  type TeammateSubject,
  useTeammateSidebarOrThrow,
} from '../../context/teammate-sidebar';
import { PaneLoading } from '../panes/pane-states';
import {
  subjectName,
  TeammateSidebarBody,
} from '../shared/teammate-sidebar-body';

/**
 * The sidebar on touch: a bottom sheet over the conversation, tall enough
 * for a pane, dismissed by drag, the scrim or Back.
 */
export function MobileTeammateSidebar(props: { subject: TeammateSubject }) {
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
          aria-label={t('teammateSidebar.label', {
            name: subjectName(props.subject),
          })}
          targetHeight={88}
        >
          <MobileDrawer.Handle />
          <MobileDrawer.ScrollBody>
            <Suspense fallback={<PaneLoading />}>
              <TeammateSidebarBody subject={props.subject} />
            </Suspense>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
