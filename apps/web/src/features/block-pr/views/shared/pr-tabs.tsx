import { DiffCounts } from '@app/components/diff-view';
import { useViewTabHotkeys } from '@app/components/view-shell';
import { useChanges } from '@app/features/changes/changes';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import {
  splitRootScope,
  useSplitPanel,
} from '@components/app/split-layout/layoutUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { Tabs } from '@ui';
import { Show } from 'solid-js';
import { usePrPage } from '../../context/pr-page-context';
import { PrTabsSkeleton } from './pr-overview-skeleton';
import type { PrPageTab, PrTabSelectionSource } from './pr-page-pager';

/** Both touch input paths commit through the same traced, host-owned layout. */
export function usePrTabSelection() {
  const { layout } = useChanges();
  const flow = useFlow();
  return (tab: PrPageTab, source: PrTabSelectionSource = 'tap') =>
    fireAndForget(
      flow.task('pr.switch-tab', async (span) => {
        span.setAttr('pr.tab', tab);
        span.setAttr('pr.tab.source', source);
        if (tab === 'changes') layout.open();
        else layout.close();
      }),
      'pr-tab'
    );
}

export function PrTabs(props: {
  fullWidth?: boolean;
  size?: 'xs' | 'sm' | 'md' | 'lg';
  onSelect?: (tab: PrPageTab) => void;
}) {
  const { page, status } = usePrPage();
  // The tabs arrive with the page they switch, not ahead of it.
  const loading = () => !page() && status?.() !== 'error';
  const { layout } = useChanges();
  const commit = usePrTabSelection();
  const panel = useSplitPanel();
  let tabs: HTMLElement | undefined;
  const active = () => (layout.changesVisible() ? 'changes' : 'overview');
  const select = (value: PrPageTab) => {
    if (props.onSelect) props.onSelect(value);
    else commit(value);
  };
  if (panel)
    useViewTabHotkeys({
      scopeId: splitRootScope(panel),
      tabs: () => tabs,
      ids: () => ['overview', 'changes'] as const,
      activeId: active,
      setActiveId: select,
      label: (id) =>
        id === 'overview' ? t('prPage.overview') : t('prPage.changes'),
    });
  return (
    <Show
      when={!loading()}
      fallback={
        <PrTabsSkeleton size={props.size} fullWidth={props.fullWidth} />
      }
    >
      <Tabs
        ref={(element) => (tabs = element)}
        aria-label={t('prPage.sections')}
        value={active()}
        onChange={select}
        size={props.size ?? 'md'}
        touch="pill"
        fullWidth={props.fullWidth}
        options={[
          {
            value: 'overview',
            label: t('prPage.overview'),
          },
          {
            value: 'changes',
            label: t('prPage.changes'),
            prioritizeLabel: props.fullWidth,
            accessory: (
              <Show
                when={
                  page()?.pullRequest.additions != null &&
                  page()?.pullRequest.deletions != null
                }
              >
                <DiffCounts
                  additions={page()?.pullRequest.additions ?? 0}
                  deletions={page()?.pullRequest.deletions ?? 0}
                />
              </Show>
            ),
          },
        ]}
      />
    </Show>
  );
}
