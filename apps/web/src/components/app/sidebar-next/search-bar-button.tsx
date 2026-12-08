import { requestSearchFocus } from '@app/features/next-soup/soup-view/search-controllers';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { globalSplitManager } from '@app/signal/splitLayout';
import { navigateToSidebarView } from '@components/app/app-sidebar/sidebar';
import { TOKENS } from '@core/hotkey/tokens';
import MagnifyingGlassIcon from '@icon/system/regular/magnifying-glass.svg';
import { Button, cn } from '@ui';
import { useSplitLayout } from '../split-layout/layout';
import { RailItemFace } from './rail-item-face';
import { useSidebarPrefs } from './use-sidebar-prefs';

/** Opens Search from the compact rail; Shift+click opens it in a new split. */
export const SearchRailButton = () => {
  const analytics = useAnalytics();
  const { openWithSplit } = useSplitLayout();
  const { railExpanded } = useSidebarPrefs();

  const openSearch = (newSplit: boolean) => {
    analytics.track('sidebar_click', { view: 'search' });

    let split = globalSplitManager()?.activeSplit();
    const content = split?.content();

    if (
      !newSplit &&
      split &&
      content?.type === 'component' &&
      content.id === 'search'
    ) {
      requestSearchFocus(split.id);
      globalSplitManager()?.returnFocus();
      return;
    }

    split = navigateToSidebarView({
      viewId: 'search',
      shiftKey: newSplit,
      openWithSplit,
      referredFrom: 'sidebar',
    });
    if (split) requestSearchFocus(split.id);
    globalSplitManager()?.returnFocus();
  };

  return (
    <Button
      aria-label={t('nav.search')}
      size="icon-md"
      variant="ghost"
      tooltip={{
        content: t('nav.search'),
        placement: 'right',
        disabled: railExpanded(),
        hotkey: TOKENS.sidebar.goTo.search,
      }}
      data-sidebar-next-search=""
      class={cn(
        'shrink-0 rounded-xl',
        railExpanded()
          ? 'aspect-auto h-10 w-full justify-start gap-0'
          : 'size-10'
      )}
      onClick={(event: MouseEvent) => openSearch(event.shiftKey)}
    >
      <RailItemFace label={t('nav.search')}>
        <MagnifyingGlassIcon class="size-5" />
      </RailItemFace>
    </Button>
  );
};
