import { openAgentsPage } from '@app/features/agents-view/primitives/open-page';
import { useMobileSettings } from '@app/features/settings/context/mobile-settings';
import { SettingsPage } from '@app/features/settings/primitives';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { toast } from '@core/component/Toast/Toast';
import { useUserId } from '@core/context/user';
import { useRoutinesDiscover } from '../routine-suggestions/routine-suggestions';
import { getErrorMessage } from './core/routine-draft';
import { createRoutineListSource } from './queries/routine-sources';
import { useRoutineRowMenuActions } from './routine-row-menu-actions';
import { MobileRoutinesListLayout } from './views/mobile/routines-list-header';
import { RoutinesListView } from './views/routines-list';

/** Settings → Routines: the touch entry to the list the Agents sidebar links on desktop. */
export function RoutineSettings() {
  const layout = useSplitLayout();
  const settings = useMobileSettings();
  const userId = useUserId();
  const discover = useRoutinesDiscover({ onLeave: () => settings.close() });
  const source = createRoutineListSource((error) =>
    toast.alert('Could not update routine', { subtext: getErrorMessage(error) })
  );
  const open = (id: string) => {
    settings.close();
    openAgentsPage(layout, 'routines', { routineId: id });
  };
  // Settings is one pane: nothing opens beside the list.
  const menu = useRoutineRowMenuActions(source, { open });
  const create = () => {
    settings.close();
    // Starting a routine opens its page in Agents, as on desktop.
    layout.popoverSplit({ type: 'component', id: 'routine-compose' });
  };
  return (
    <SettingsPage title="Routines" bodyClass="[--mobile-content-inset-top:0px]">
      <RoutinesListView
        source={source}
        userId={userId}
        mobileLayout={MobileRoutinesListLayout}
        discover={discover()}
        onCreate={create}
        onOpen={open}
        menu={menu}
      />
    </SettingsPage>
  );
}
