/**
 * The person's artifacts on desktop Home, under the composer: each a live
 * page with its name, its owner when that isn't them, Open, and a menu to
 * move or remove it; then Add widget. They start once Home has painted and
 * the browser is idle, and a page that fails collapses to one line, so Home
 * never waits on a widget or goes blank because of one.
 */

import { HomeSectionBoundary } from '@app/features/home/home-section-boundary';
import { t } from '@app/lib/i18n';
import {
  beginInteraction,
  TraceFlow,
  usePending,
} from '@app/observability/flow';
import { useUserId } from '@core/context/user';
import { idToDisplayName } from '@core/user/util';
import ArrowDown from '@icon/system/regular/arrow-down.svg';
import ArrowUp from '@icon/system/regular/arrow-up.svg';
import ArrowsOutSimple from '@icon/system/regular/arrows-out-simple.svg';
import DotsThree from '@icon/system/regular/dots-three.svg';
import Plus from '@icon/system/regular/plus.svg';
import Trash from '@icon/system/regular/trash.svg';
import { useUserNames } from '@queries/auth';
import { queryReadyGate } from '@queries/gate';
import type { ArtifactHomeWidget } from '@service-storage/artifacts';
import { Button, Card, Dropdown } from '@ui';
import { For, Match, Show, Switch } from 'solid-js';
import { useOpenRailArtifact } from '../components/rail-pins';
import {
  DESKTOP_WIDGET_MAX_HEIGHT,
  moveWidget,
  WIDGET_READY_TIMEOUT_MS,
  widgetProps,
} from '../core/home-widgets';
import {
  createIdleStart,
  createWidgetLoad,
} from '../primitives/create-home-widget-load';
import {
  useHomeWidgets,
  useRemoveHomeWidget,
  useReorderHomeWidgets,
} from '../queries/home-widgets';
import { useAddToHome } from './shared/add-to-home';
import { HomeWidgetPage } from './shared/home-widget-page';
import { useHomeWidgetsAvailable } from './shared/home-widgets-available';

type WidgetActions = {
  open: (documentId: string, shiftKey: boolean) => void;
  move: (documentId: string, delta: -1 | 1) => void;
  remove: (documentId: string) => void;
  remix: (widget: ArtifactHomeWidget) => void;
  remixing: () => boolean;
};

function WidgetMenu(props: {
  widget: ArtifactHomeWidget;
  first: boolean;
  last: boolean;
  actions: WidgetActions;
}) {
  return (
    <Dropdown>
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        class="shrink-0 text-ink-muted"
        aria-label={t('artifacts.homeWidgetActions', {
          name: props.widget.name,
        })}
      >
        <DotsThree class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-48 max-w-80">
        <Dropdown.Group>
          <Dropdown.Item
            disabled={props.first}
            onSelect={() => props.actions.move(props.widget.documentId, -1)}
          >
            <ArrowUp class="size-4 shrink-0" />
            <span class="flex-1 truncate">
              {t('artifacts.homeWidgetMoveUp')}
            </span>
          </Dropdown.Item>
          <Dropdown.Item
            disabled={props.last}
            onSelect={() => props.actions.move(props.widget.documentId, 1)}
          >
            <ArrowDown class="size-4 shrink-0" />
            <span class="flex-1 truncate">
              {t('artifacts.homeWidgetMoveDown')}
            </span>
          </Dropdown.Item>
          <Dropdown.Item
            onSelect={() => props.actions.remove(props.widget.documentId)}
          >
            <Trash class="size-4 shrink-0" />
            <span class="flex-1 truncate">{t('artifacts.homeRemove')}</span>
          </Dropdown.Item>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}

/** One widget: its header over its live page, or its failure line. */
function DesktopHomeWidget(props: {
  widget: ArtifactHomeWidget;
  first: boolean;
  last: boolean;
  actions: WidgetActions;
}) {
  const userId = useUserId();
  const load = createWidgetLoad(WIDGET_READY_TIMEOUT_MS);
  const mine = () => props.widget.ownerId === userId();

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
            onClick={() => props.actions.remove(props.widget.documentId)}
          >
            {t('artifacts.homeRemove')}
          </Button>
        </p>
      </Match>
      <Match when={true}>
        <section
          class="flex min-w-0 flex-col gap-1.5"
          aria-label={props.widget.name}
          data-home-widget={props.widget.documentId}
        >
          <header class="flex min-w-0 items-center gap-1.5 text-sm">
            <span class="min-w-0 shrink truncate font-medium text-ink">
              {props.widget.name}
            </span>
            <Show when={!mine()}>
              <span class="min-w-0 shrink truncate text-ink-extra-muted">
                {t('artifacts.homeWidgetOwner', {
                  name: idToDisplayName(props.widget.ownerId),
                })}
              </span>
              <Button
                variant="ghost"
                size="sm"
                class="shrink-0 text-ink-muted"
                disabled={props.actions.remixing()}
                onClick={() => props.actions.remix(props.widget)}
              >
                {props.actions.remixing()
                  ? t('artifacts.galleryRemixing')
                  : t('artifacts.homeWidgetRemixHint')}
              </Button>
            </Show>
            <span class="flex-1" />
            <Button
              variant="ghost"
              size="icon-sm"
              class="shrink-0 text-ink-muted"
              aria-label={t('artifacts.embedOpen', { name: props.widget.name })}
              tooltip={{ content: t('artifacts.homeWidgetOpen') }}
              onClick={(event: MouseEvent) =>
                props.actions.open(props.widget.documentId, event.shiftKey)
              }
            >
              <ArrowsOutSimple class="size-4" />
            </Button>
            <WidgetMenu
              widget={props.widget}
              first={props.first}
              last={props.last}
              actions={props.actions}
            />
          </header>
          <Card variant="raised" class="overflow-hidden">
            <TraceFlow
              name="artifact.home_widget"
              attributes={{ 'artifact.id': props.widget.documentId }}
            >
              <HomeWidgetPage
                widget={props.widget}
                maxHeight={DESKTOP_WIDGET_MAX_HEIGHT}
                interactive
                onLoadState={load.report}
              />
            </TraceFlow>
          </Card>
        </section>
      </Match>
    </Switch>
  );
}

function WidgetList() {
  const widgets = useHomeWidgets(() => true);
  const remove = useRemoveHomeWidget();
  const reorder = useReorderHomeWidgets();
  const addToHome = useAddToHome();
  const openArtifact = useOpenRailArtifact();
  usePending('home.widgets.list', () => widgets.isPending);

  const list = () => (queryReadyGate(widgets) ? widgets.data : []);
  // Warms the name cache the owners' display names read.
  useUserNames({ userIds: () => list().map((widget) => widget.ownerId) });

  const actions: WidgetActions = {
    open: (documentId, shiftKey) => {
      const interaction = beginInteraction('artifact.home_widget.open', {
        attributes: { 'artifact.id': documentId },
      });
      try {
        openArtifact(documentId, shiftKey);
      } finally {
        interaction.end();
      }
    },
    move: (documentId, delta) => {
      const order = moveWidget(
        list().map((widget) => widget.documentId),
        documentId,
        delta
      );
      if (order) reorder.mutate(order);
    },
    remove: (documentId) => remove.mutate(documentId),
    remix: (widget) =>
      addToHome.add(widget.documentId, {
        source: 'home',
        remixFirst: true,
        scene: widget.settings.scene ?? undefined,
        props: widgetProps(widget.settings.props),
        replaces: widget.documentId,
      }),
    remixing: addToHome.pending,
  };

  return (
    <section
      aria-label={t('artifacts.homeWidgets')}
      class="flex min-w-0 flex-col gap-6"
      data-home-widgets=""
    >
      <For each={list()}>
        {(widget, index) => (
          <HomeSectionBoundary title="widget" fallback={null}>
            <DesktopHomeWidget
              widget={widget}
              first={index() === 0}
              last={index() === list().length - 1}
              actions={actions}
            />
          </HomeSectionBoundary>
        )}
      </For>
      <div>
        <Button
          variant="ghost"
          size="sm"
          class="text-ink-muted"
          disabled={addToHome.pending()}
          onClick={addToHome.pickAndAdd}
        >
          <Plus class="size-4" />
          {t('artifacts.homeAddWidget')}
        </Button>
      </div>
    </section>
  );
}

/**
 * Desktop Home's widgets. Nothing is asked or mounted until Home has painted
 * and the browser is idle; a native app shows none.
 */
export function HomeWidgets() {
  const available = useHomeWidgetsAvailable();
  const started = createIdleStart();
  return (
    <Show when={available() && started()}>
      <TraceFlow name="home.widgets">
        <WidgetList />
      </TraceFlow>
    </Show>
  );
}
