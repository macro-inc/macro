import { DraftOriginBar } from '@app/features/suggestions/components/draft-origin-bar';
import { openSuggestion } from '@app/features/suggestions/suggestion-actions';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useSplitLayout } from '@components/app/split-layout/layout';
import type {
  SplitHandle,
  SplitState,
} from '@components/app/split-layout/layoutManager';
import { registerSplitHotkeys } from '@components/app/split-layout/registerSplitHotkeys';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { createSignal, Match, Show, Switch } from 'solid-js';

/** A list's own scope, which extends its selection with Shift+Up/Down as real lists do. */
function List() {
  const [attach, scopeId] = useHotkeyDOMScope('list');
  const [extended, setExtended] = createSignal(0);
  registerHotkey({
    hotkey: ['shift+arrowdown', 'shift+arrowup'],
    scopeId,
    description: 'Extend selection',
    keyDownHandler: () => {
      setExtended((count) => count + 1);
      return true;
    },
  });

  // Rows that open an item another split may already show: some open on
  // press, as the Agents sidebar's do, others on click.
  const openR1 = () =>
    globalSplitManager()?.openWithSplit(
      { type: 'md', id: 'r1' },
      { preferNewSplit: true }
    );

  // A row that opens its item in place, as Tasks and Mail lists do: the
  // open replaces the row the press focused.
  const [openedInPlace, setOpenedInPlace] = createSignal(false);

  return (
    <div ref={attach} data-extended={extended()}>
      <button type="button">List row</button>
      <Show when={!openedInPlace()} fallback={<p>Opened in place</p>}>
        <button type="button" onClick={() => setOpenedInPlace(true)}>
          Open in place
        </button>
      </Show>
      <button type="button" onMouseDown={openR1}>
        Open r1 on press
      </button>
      <button type="button" onClick={openR1}>
        Open r1 on click
      </button>
    </div>
  );
}

/** A database-like grid that extends its cell range with Shift+Arrow. */
function Grid() {
  const [ranged, setRanged] = createSignal(0);

  return (
    <div
      role="grid"
      tabIndex={0}
      data-owns-arrow-keys
      data-ranged={ranged()}
      onKeyDown={(event) => {
        if (event.shiftKey && event.key.startsWith('Arrow')) {
          setRanged((count) => count + 1);
        }
      }}
    >
      Grid
    </div>
  );
}

/**
 * The pane's hotkey scope and split hotkeys as the real panel registers them,
 * without its header, toolbar, and app-wide providers.
 */
export function SplitPanel(props: {
  split: SplitState;
  handle: SplitHandle;
  active: boolean;
  setPanelRef: (ref: HTMLDivElement) => void;
}) {
  const [attachHotKeys, splitHotkeyScope] = useHotkeyDOMScope(
    `split=${props.split.id}`
  );
  const layout = useSplitLayout();
  // Each press opens another suggestion, so For you's search changes each time.
  let opened = 0;
  registerSplitHotkeys({
    splitHotkeyScope,
    insertSplit: () => {},
    closeSplit: () => props.handle.close(),
    toggleSpotlight: () => props.handle.toggleSpotlight(),
    canGoBack: () => false,
    goBack: () => {},
    canGoForward: () => false,
    goForward: () => {},
    goToList: () => {},
    splitName: () => props.split.content.id,
    getSplitCount: () => layout.getSplitCount(),
    isNotUnifiedList: () => true,
  });

  return (
    <div
      ref={(element) => {
        attachHotKeys(element);
        props.setPanelRef(element);
      }}
      tabIndex={-1}
      data-pane={props.split.content.id}
      data-active={props.active}
      style={{ height: '100%', border: '1px solid #888' }}
    >
      <strong>{props.split.content.id}</strong>
      <Switch>
        <Match when={props.split.content.id === 'list'}>
          <List />
        </Match>
        <Match when={props.split.content.id === 'grid'}>
          <Grid />
        </Match>
        <Match when={props.split.content.id === 'thread'}>
          {/* A drafted reply's footer, as a thread shows it under the draft. */}
          <DraftOriginBar
            onOpenSuggestion={() =>
              openSuggestion(
                layout,
                { id: `suggestion-${++opened}`, status: 'open' },
                globalSplitManager(),
                props.handle
              )
            }
            onRewrite={() => {}}
          />
        </Match>
      </Switch>
      <textarea aria-label={`${props.split.content.id} draft`} />
    </div>
  );
}
