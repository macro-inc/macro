/**
 * The person's artifacts on touch Home, which is the Notifications list: a
 * compact Widgets section at its top that the person can fold away, and that
 * stays folded. Each page shows live but takes no input, so the list scrolls
 * over it, short enough to keep the inbox in reach; a tap opens the artifact
 * full screen. Adding and removing go through the artifact's title menu.
 */

import {
  type CollapsedSidebarSectionsState,
  createCollapsedSidebarSectionsStorage,
  setSidebarSectionCollapsed,
} from '@app/components/view-shell/collapsed-sections';
import { HomeSectionBoundary } from '@app/features/home/home-section-boundary';
import { t } from '@app/lib/i18n';
import { makePersistedState } from '@app/lib/persistence';
import {
  beginInteraction,
  TraceFlow,
  usePending,
} from '@app/observability/flow';
import { useSplitLayout } from '@components/app/split-layout/layout';
import { useUserId } from '@core/context/user';
import CaretDown from '@icon/system/regular/caret-down.svg';
import { queryReadyGate } from '@queries/gate';
import type { ArtifactHomeWidget } from '@service-storage/artifacts';
import { Button, cn } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  TOUCH_WIDGET_MAX_HEIGHT,
  WIDGET_READY_TIMEOUT_MS,
} from '../../core/home-widgets';
import {
  createIdleStart,
  createWidgetLoad,
} from '../../primitives/create-home-widget-load';
import {
  useHomeWidgets,
  useRemoveHomeWidget,
} from '../../queries/home-widgets';
import { HomeWidgetPage } from '../shared/home-widget-page';
import { useHomeWidgetsAvailable } from '../shared/home-widgets-available';

/** The section's id in the remembered folded sections. */
const SECTION_ID = 'home-widgets';

function MobileHomeWidget(props: {
  widget: ArtifactHomeWidget;
  onOpen: (documentId: string) => void;
  onRemove: (documentId: string) => void;
}) {
  const load = createWidgetLoad(WIDGET_READY_TIMEOUT_MS);
  const open = () => props.onOpen(props.widget.documentId);

  return (
    <Switch>
      <Match when={load.state() === 'failed'}>
        <p
          role="status"
          class="flex min-w-0 items-center gap-1 text-sm text-ink-muted"
        >
          <span class="min-w-0 truncate">
            {t('artifacts.homeWidgetFailed', { name: props.widget.name })}
          </span>
          <span aria-hidden="true">·</span>
          <Button
            variant="ghost"
            size="sm"
            class="shrink-0"
            onClick={() => props.onRemove(props.widget.documentId)}
          >
            {t('artifacts.homeRemove')}
          </Button>
        </p>
      </Match>
      <Match when={true}>
        {/* A frame is interactive content, which a <button> may not hold. */}
        <div
          role="button"
          tabIndex={0}
          aria-label={t('artifacts.embedOpen', { name: props.widget.name })}
          class="flex min-w-0 flex-col gap-1 rounded-xl"
          data-press-surface=""
          data-home-widget={props.widget.documentId}
          onClick={open}
          onKeyDown={(event) => {
            if (event.key !== 'Enter' && event.key !== ' ') return;
            event.preventDefault();
            open();
          }}
        >
          <span class="min-w-0 truncate text-sm font-medium text-ink">
            {props.widget.name}
          </span>
          <div class="overflow-hidden rounded-xl border border-edge-muted bg-surface">
            <TraceFlow
              name="artifact.home_widget"
              attributes={{ 'artifact.id': props.widget.documentId }}
            >
              <HomeWidgetPage
                widget={props.widget}
                maxHeight={TOUCH_WIDGET_MAX_HEIGHT}
                interactive={false}
                onLoadState={load.report}
              />
            </TraceFlow>
          </div>
        </div>
      </Match>
    </Switch>
  );
}

function WidgetSection() {
  const userId = useUserId();
  const widgets = useHomeWidgets(() => true);
  const remove = useRemoveHomeWidget();
  const layout = useSplitLayout();
  usePending('home.widgets.list', () => widgets.isPending);
  const list = () => (queryReadyGate(widgets) ? widgets.data : []);

  const [sections, setSections] = makePersistedState(
    createStore<CollapsedSidebarSectionsState>({
      collapsedSidebarSectionIds: [],
    }),
    {
      storages: createCollapsedSidebarSectionsStorage({
        key: 'home-touch-sections',
        userId,
        restore: true,
      }),
    }
  );
  const open = () => !sections.collapsedSidebarSectionIds.includes(SECTION_ID);
  const toggle = () =>
    setSections(
      'collapsedSidebarSectionIds',
      setSidebarSectionCollapsed(SECTION_ID, !open())
    );

  const openArtifact = (documentId: string) => {
    const interaction = beginInteraction('artifact.home_widget.open', {
      attributes: { 'artifact.id': documentId },
    });
    try {
      // A phone shows one pane: the artifact opens in place, full screen.
      layout.openWithSplit(
        { type: 'artifact', id: documentId },
        { activate: true }
      );
    } finally {
      interaction.end();
    }
  };

  return (
    <Show when={list().length > 0}>
      <section
        aria-label={t('artifacts.homeWidgets')}
        class="flex min-w-0 flex-col gap-2 px-4 pt-1 pb-3"
        data-home-widgets=""
      >
        <Button
          variant="ghost"
          size="sm"
          class="-ml-2 self-start text-ink-muted"
          aria-expanded={open()}
          aria-label={
            open()
              ? t('artifacts.homeWidgetsHide')
              : t('artifacts.homeWidgetsShow')
          }
          onClick={toggle}
        >
          {t('artifacts.homeWidgets')}
          <CaretDown
            class={cn('size-4 transition-transform', !open() && 'rotate-180')}
          />
        </Button>
        <Show when={open()}>
          <For each={list()}>
            {(widget) => (
              <HomeSectionBoundary title="widget" fallback={null}>
                <MobileHomeWidget
                  widget={widget}
                  onOpen={openArtifact}
                  onRemove={(documentId) => remove.mutate(documentId)}
                />
              </HomeSectionBoundary>
            )}
          </For>
        </Show>
      </section>
    </Show>
  );
}

/**
 * Touch Home's widgets, above the Notifications list. Nothing is asked or
 * mounted until the list has painted and the browser is idle; a native app
 * shows none.
 */
export function MobileHomeWidgets() {
  const available = useHomeWidgetsAvailable();
  const started = createIdleStart();
  return (
    <Show when={available() && started()}>
      <TraceFlow name="home.widgets">
        <WidgetSection />
      </TraceFlow>
    </Show>
  );
}
