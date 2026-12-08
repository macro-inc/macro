import {
  createMenuOpen,
  setCreateMenuOpen,
} from '@app/features/command/Launcher';
import { APP_TOUR } from '@app/features/command/sidebar/tour';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { TOKENS } from '@core/hotkey/tokens';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button, cn } from '@ui';
import { tourTarget } from '@ui/components/Tour';
import { RailItemFace } from './rail-item-face';
import { useSidebarPrefs } from './use-sidebar-prefs';

/** The rail and keyboard shortcut open the same desktop launcher. */
export const SidebarRailCreateButton = () => {
  const analytics = useAnalytics();
  const createMenuTarget = tourTarget(APP_TOUR.createMenu);
  const { railExpanded } = useSidebarPrefs();
  return (
    <Button
      aria-label={t('nav.create')}
      tooltip={{
        content: t('nav.create'),
        placement: 'right',
        disabled: railExpanded(),
        hotkey: TOKENS.global.createCommand,
      }}
      ref={createMenuTarget}
      variant="ghost"
      class={cn(
        'shrink-0',
        railExpanded()
          ? 'aspect-auto h-10 w-full justify-start gap-0'
          : 'size-10'
      )}
      size="icon-md"
      aria-haspopup="dialog"
      aria-expanded={createMenuOpen()}
      onClick={() => {
        if (!createMenuOpen())
          analytics.track('create_menu_open', { from: 'sidebar' });
        setCreateMenuOpen((open) => !open);
      }}
    >
      <RailItemFace label={t('nav.create')}>
        <PlusIcon class="size-5" />
      </RailItemFace>
    </Button>
  );
};
