import { Telemetry } from '@macro-inc/observability';
import {
  createMemo,
  ErrorBoundary,
  For,
  type JSX,
  Match,
  Suspense,
  Switch,
} from 'solid-js';
import { match } from 'ts-pattern';
import { useGenerativeUi } from './context/generative-ui';
import { Col, Row, View } from './core/Layout';
import { titledWidgets } from './core/view-title';
import type {
  View as ComposedView,
  Widget,
  WidgetOf,
  WidgetType,
} from './view';
import { AgentUpdates } from './widgets/AgentUpdates';
import { BotCredential } from './widgets/BotCredential';
import { Callout } from './widgets/Callout';
import { Cards } from './widgets/Cards';
import { ChannelMessage } from './widgets/ChannelMessage';
import { Chart } from './widgets/Chart';
import { Choices } from './widgets/Choices';
import { Comparison } from './widgets/Comparison';
import { Events } from './widgets/Events';
import { List } from './widgets/List';
import { Md } from './widgets/Md';
import { Stats } from './widgets/Stats';
import { Steps } from './widgets/Steps';
import { Table } from './widgets/Table';
import { Tags } from './widgets/Tags';
import { Timeline } from './widgets/Timeline';

/**
 * The single, exhaustive node renderer. One `match()` arm per widget `type`
 * dispatches to its real-props component, spreading the schema node directly.
 * The `container` arm recurses through {@link Container}. There is no registry
 * and no `<Dynamic>`: adding a widget means adding one arm here (and the
 * `.exhaustive()` keeps it honest). A widget from a newer server than this
 * build draws nothing rather than failing the whole view.
 */
export function Render(props: { node: Widget }): JSX.Element {
  return match(props.node)
    .with({ type: 'md' }, (n) => <Md {...n} />)
    .with({ type: 'timeline' }, (n) => <Timeline {...n} />)
    .with({ type: 'channelMessage' }, (n) => <ChannelMessage {...n} />)
    .with({ type: 'list' }, (n) => <List {...n} />)
    .with({ type: 'events' }, (n) => <Events {...n} />)
    .with({ type: 'cards' }, (n) => <Cards {...n} />)
    .with({ type: 'tags' }, (n) => <Tags {...n} />)
    .with({ type: 'agentUpdates' }, (n) => <AgentUpdates {...n} />)
    .with({ type: 'botCredential' }, (n) => <BotCredential {...n} />)
    .with({ type: 'chart' }, (n) => <Chart {...n} />)
    .with({ type: 'table' }, (n) => (
      <Generative summary={n.summary}>
        <Table {...n} />
      </Generative>
    ))
    .with({ type: 'stats' }, (n) => (
      <Generative summary={n.summary}>
        <Stats {...n} />
      </Generative>
    ))
    .with({ type: 'comparison' }, (n) => (
      <Generative summary={n.summary}>
        <Comparison {...n} />
      </Generative>
    ))
    .with({ type: 'choices' }, (n) => (
      <Generative summary={n.summary}>
        <Choices {...n} />
      </Generative>
    ))
    .with({ type: 'callout' }, (n) => (
      <Generative summary={n.summary}>
        <Callout {...n} />
      </Generative>
    ))
    .with({ type: 'steps' }, (n) => (
      <Generative summary={n.summary}>
        <Steps {...n} />
      </Generative>
    ))
    .with({ type: 'container' }, (n) => <Container node={n} />)
    .exhaustive(() => null);
}

/**
 * A widget generative UI added: drawn only with its flag on. Off, it is its
 * one-line summary in muted text, or nothing; while the flag loads, nothing.
 */
function Generative(props: {
  summary?: string | null;
  children: JSX.Element;
}): JSX.Element {
  const state = useGenerativeUi();
  return (
    <Switch>
      <Match when={state() === 'on'}>{props.children}</Match>
      <Match when={state() === 'off' && props.summary}>
        {(summary) => (
          <p
            data-generative-summary
            class="text-sm leading-5 text-ink-muted wrap-break-word"
          >
            {summary()}
          </p>
        )}
      </Match>
    </Switch>
  );
}

/**
 * Widgets that must always span the full width of their container — they never
 * share a horizontal row, so e.g. a `list` dropped into a `row` still renders
 * full-width on its own line instead of being squished into a column.
 */
const FULL_WIDTH_TYPES: ReadonlySet<WidgetType> = new Set<WidgetType>([
  'list',
  'events',
  'tags',
  'agentUpdates',
  'table',
  'stats',
  'comparison',
  'choices',
  'steps',
]);

/**
 * Renders a `container` node: picks {@link RowLayout} or {@link Col} by
 * `direction` (defaulting to a column) and recurses each child through
 * {@link Render}. In a column every child is already full width.
 */
function Container(props: { node: WidgetOf<'container'> }): JSX.Element {
  const node = () => props.node;
  return match(node().direction)
    .with('row', () => <RowLayout node={node()} />)
    .otherwise(() => (
      <Col gap={node().gap} align={node().align} justify={node().justify}>
        <For each={node().children}>{(child) => <Render node={child} />}</For>
      </Col>
    ));
}

type RowSegment =
  | { full: true; item: Widget }
  | { full: false; items: Widget[] };

/**
 * Lays out a `row` container: full-width-only widgets ({@link FULL_WIDTH_TYPES})
 * break onto their own full-width line, while runs of normal widgets share a
 * row. Segments stack in a column.
 */
function RowLayout(props: { node: WidgetOf<'container'> }): JSX.Element {
  const segments = createMemo<RowSegment[]>(() => {
    const out: RowSegment[] = [];
    let run: Widget[] = [];
    const flush = () => {
      if (run.length > 0) {
        out.push({ full: false, items: run });
        run = [];
      }
    };
    for (const child of props.node.children) {
      if (FULL_WIDTH_TYPES.has(child.type)) {
        flush();
        out.push({ full: true, item: child });
      } else {
        run.push(child);
      }
    }
    flush();
    return out;
  });

  return (
    <Col gap={props.node.gap}>
      <For each={segments()}>
        {(seg) =>
          seg.full ? (
            <Render node={seg.item} />
          ) : (
            <Row
              gap={props.node.gap}
              align={props.node.align}
              justify={props.node.justify}
              wrap={props.node.wrap}
            >
              <For each={seg.items}>{(item) => <Render node={item} />}</For>
            </Row>
          )
        }
      </For>
    </Col>
  );
}

/**
 * Renders a composed view: the layout {@link View} shell with each top-level
 * widget mapped through {@link Render}. The whole tree is wrapped in ONE
 * ErrorBoundary + Suspense (per the entity-lib idiom — the exhaustive match
 * makes per-widget boundaries unnecessary).
 */
export function Compose(props: { view: ComposedView }): JSX.Element {
  const shown = createMemo(() => titledWidgets(props.view));
  const generativeUi = useGenerativeUi();
  return (
    <ErrorBoundary
      fallback={(err) => {
        Telemetry.error(err, {
          surface: 'dynamic-ui',
          widgetTypes: props.view.widgets
            .map((widget) => widget.type)
            .join(','),
        });
        return (
          <div class="border-edge-muted text-ink-extra-muted rounded border border-dashed p-3 text-xs">
            Failed to render view: {String(err)}
          </div>
        );
      }}
    >
      <Suspense
        fallback={<div class="text-ink-muted p-3 text-sm">Loading…</div>}
      >
        {/* With generative UI the view is one column at the cards' width,
            its narrative at the cards' text size, so title, prose and cards
            read as one answer. */}
        <View
          title={shown().title}
          class={
            generativeUi() === 'on'
              ? 'mx-auto max-w-2xl text-sm leading-6 [&_[data-agent-card]]:max-w-none'
              : undefined
          }
        >
          <For each={shown().widgets}>
            {(widget) => <Render node={widget} />}
          </For>
        </View>
      </Suspense>
    </ErrorBoundary>
  );
}
