/**
 * The office editors' ribbon (presentations, spreadsheets, Word files): a
 * strip of tabs (with contextual tabs for the selection) over the open tab's
 * commands, in named groups, as in PowerPoint's classic ribbon. Each editor
 * supplies its tabs; the controls inside them are in `./controls`.
 */

import {
  makePersistedState,
  type PersistenceStorage,
} from '@app/lib/persistence';
import { createLabelCollapse } from '@core/signal/create-label-collapse';
import CaretDown from '@icon/system/regular/caret-down.svg';
import CaretUp from '@icon/system/regular/caret-up.svg';
import { Button } from '@ui/components/Button';
import {
  createEffect,
  createSignal,
  For,
  type JSX,
  on,
  onCleanup,
  Show,
  untrack,
} from 'solid-js';
import {
  type RibbonLayout,
  RibbonLayoutContext,
  type RibbonLevel,
} from './controls';
import { RIBBON_ROW_HEIGHT, RIBBON_TAB_ROW_HEIGHT } from './metrics';

export interface RibbonTab {
  id: string;
  label: string;
  /** Shown only for the current selection, highlighted. */
  contextual?: boolean;
  content: () => JSX.Element;
}

/**
 * Fits the open tab on one line as PowerPoint does: groups drop their
 * captions to icons one at a time, rightmost first, until the row fits
 * (`createLabelCollapse`, as the app's headers do), and get them back as it
 * widens. Whatever still doesn't fit scrolls.
 */
interface RibbonGroupEntry {
  id: string;
  element: () => HTMLElement | undefined;
}

/** Left to right on screen; a group not yet in the page goes last. */
function byPosition(a: RibbonGroupEntry, b: RibbonGroupEntry): number {
  const left = a.element();
  const right = b.element();
  if (!left || !right) return left ? -1 : right ? 1 : 0;
  return left.compareDocumentPosition(right) & Node.DOCUMENT_POSITION_FOLLOWING
    ? -1
    : 1;
}

/** A group's steps down, in order: small buttons, icons only, folded. */
const STEPS = ['small', 'icons', 'folded'] as const;

function createRibbonFit(refocus: () => void) {
  const [row, setRow] = createSignal<HTMLDivElement>();
  const [groups, setGroups] = createSignal<readonly RibbonGroupEntry[]>([]);
  let next = 0;
  // Read when measuring, after the groups have their elements. As in
  // PowerPoint, the rightmost group steps all the way down (small buttons,
  // icons, folded into one button) before the next one gives anything up,
  // so the commands on the left keep their size longest.
  const steps = () =>
    [...groups()]
      .sort(byPosition)
      .reverse()
      .flatMap((group) => STEPS.map((step) => `${group.id}|${step}`));
  // A group stays folded or shrunk only while the row needs it: a step taken
  // for a wider group to its right is undone once later steps made room.
  const collapsed = createLabelCollapse(row, steps, {
    watchContent: true,
    restore: true,
  });
  const layout: RibbonLayout = {
    refocus,
    register(label, element) {
      const group = { id: `${label}#${next++}`, element };
      setGroups((all) => [...all, group]);
      onCleanup(() => setGroups((all) => all.filter((g) => g !== group)));
      return group.id;
    },
    level: (id) =>
      STEPS.reduce<RibbonLevel>(
        (level, step) =>
          collapsed(`${id}|${step}`) ? ((level + 1) as RibbonLevel) : level,
        0
      ),
  };
  return { setRow, layout };
}

export function OfficeRibbon(props: {
  tabs: RibbonTab[];
  /** Names the ribbon's test ids: `<prefix>-toolbar`, `<prefix>-tab-<id>`. */
  testIdPrefix: string;
  /**
   * The attribute that marks the ribbon as one of the editor's F6 regions
   * (`data-pptx-region`); its active tab gets `<attribute>-focus`.
   */
  regionAttribute?: string;
  /** Kept in place while clicking, so typing continues afterwards. */
  keepFocus: boolean;
  /** Gives the keyboard back to the document after a menu closes. */
  refocus: () => void;
  start?: JSX.Element;
  end?: JSX.Element;
  /** Called with the id of the tab chosen. */
  onTabChange?: (id: string) => void;
  /**
   * The tab shown, when the view picks it (it then follows `onTabChange`
   * with the tab chosen).
   */
  active?: string;
  /** Receives a function that switches tabs (to show a contextual tab). */
  controller?: (setActive: (id: string) => void) => void;
  /** Where the Show tabs only choice is kept between visits. */
  tabsOnlyStorage?: PersistenceStorage<boolean>;
  /** Drawn over the ribbon (KeyTips), given the ribbon's element. */
  overlay?: (ribbon: () => HTMLElement | undefined) => JSX.Element;
}) {
  const [active, setActiveRaw] = createSignal('home');
  // PowerPoint's "Show tabs only": the body opens over the document while a
  // tab is clicked, and closes after a command or a click elsewhere.
  const [tabsOnly, setTabsOnly] = makePersistedState(createSignal(false), {
    storages: props.tabsOnlyStorage ? [props.tabsOnlyStorage] : [],
  });
  const [peek, setPeek] = createSignal(false);
  const toggleTabsOnly = () => {
    setPeek(false);
    setTabsOnly((on) => !on);
  };
  const onKeyDown = (event: KeyboardEvent) => {
    // Only for the editor that has the keyboard (or none has it).
    const active = document.activeElement;
    const editor = root?.parentElement;
    if (active && active !== document.body && !editor?.contains(active)) return;
    if (event.key === 'F1' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      toggleTabsOnly();
    }
  };
  let root: HTMLDivElement | undefined;
  const onPointerDown = (event: PointerEvent) => {
    if (!peek()) return;
    const target = event.target;
    // Menus are portaled: a click in one belongs to the ribbon.
    if (
      target instanceof Node &&
      (root?.contains(target) ||
        (target instanceof Element && target.closest('[data-ribbon-menu]')))
    )
      return;
    setPeek(false);
  };
  document.addEventListener('keydown', onKeyDown);
  document.addEventListener('pointerdown', onPointerDown);
  onCleanup(() => {
    document.removeEventListener('keydown', onKeyDown);
    document.removeEventListener('pointerdown', onPointerDown);
  });
  const [tablist, setTablist] = createSignal<HTMLDivElement>();
  const setActive = (id: string) => {
    setActiveRaw(id);
    props.onTabChange?.(id);
  };
  const chooseTab = (id: string) => {
    // With tabs only, clicking the open tab again closes it.
    if (tabsOnly()) setPeek((open) => !(open && current()?.id === id));
    setActive(id);
  };
  props.controller?.(setActive);
  const current = () =>
    props.tabs.find((t) => t.id === (props.active ?? active())) ??
    props.tabs[0];
  const { setRow, layout } = createRibbonFit(() => props.refocus());
  const tabTestId = (id: string) => `${props.testIdPrefix}-tab-${id}`;
  // A narrow strip scrolls: keep the open tab in view, however it was chosen
  // (a contextual tab opens for the selection). Only the strip scrolls.
  createEffect(
    on(
      () => [tablist(), current()?.id] as const,
      ([strip, id]) => {
        const tab =
          id === undefined
            ? null
            : strip?.querySelector<HTMLElement>(
                `[data-testid="${tabTestId(id)}"]`
              );
        if (!strip || !tab) return;
        const start =
          tab.getBoundingClientRect().left -
          strip.getBoundingClientRect().left +
          strip.scrollLeft;
        const end = start + tab.offsetWidth;
        if (start < strip.scrollLeft) strip.scrollLeft = start;
        else if (end > strip.scrollLeft + strip.clientWidth)
          strip.scrollLeft = end - strip.clientWidth;
      }
    )
  );
  // Clicks must not move focus out of the text being edited.
  const holdFocus = (e: Event) => {
    const target = e.target as HTMLElement;
    if (
      props.keepFocus &&
      !(target instanceof HTMLInputElement) &&
      !(target instanceof HTMLSelectElement)
    )
      e.preventDefault();
  };
  const region = () =>
    props.regionAttribute ? { [props.regionAttribute]: 'ribbon' } : {};
  const regionFocus = (on: boolean) =>
    props.regionAttribute && on
      ? { [`${props.regionAttribute}-focus`]: true }
      : {};
  return (
    <div
      ref={root}
      class="relative flex shrink-0 flex-col border-edge-muted border-b bg-panel"
      data-testid={`${props.testIdPrefix}-toolbar`}
      data-tabs-only={tabsOnly()}
      {...region()}
      onPointerDown={holdFocus}
      onMouseDown={holdFocus}
    >
      <div
        class="flex items-center gap-1 px-2"
        style={{ height: `${RIBBON_TAB_ROW_HEIGHT}px` }}
      >
        <div class="flex shrink-0 items-center">{props.start}</div>
        <div
          ref={setTablist}
          role="tablist"
          aria-label="Ribbon"
          class="flex min-w-0 items-center overflow-x-auto [scrollbar-width:none]"
        >
          <For each={props.tabs}>
            {(tab) => (
              <button
                type="button"
                role="tab"
                aria-selected={current()?.id === tab.id}
                {...regionFocus(current()?.id === tab.id)}
                data-testid={tabTestId(tab.id)}
                class="relative h-8 shrink-0 whitespace-nowrap px-2.5 font-medium text-xs"
                classList={{
                  'text-ink': current()?.id === tab.id,
                  'text-ink-muted hover:text-ink':
                    current()?.id !== tab.id && !tab.contextual,
                  'text-accent': !!tab.contextual,
                }}
                onClick={() => chooseTab(tab.id)}
              >
                {tab.label}
                <Show when={current()?.id === tab.id}>
                  <span class="absolute inset-x-2 bottom-0 h-0.5 rounded-full bg-accent" />
                </Show>
              </button>
            )}
          </For>
        </div>
        <div class="min-w-0 flex-1" />
        <div class="flex shrink-0 items-center">{props.end}</div>
        <Button
          variant="ghost"
          size="icon-sm"
          class="size-6"
          aria-label={tabsOnly() ? 'Always show ribbon' : 'Show tabs only'}
          tooltip={{
            content: tabsOnly() ? 'Always show ribbon' : 'Show tabs only',
            shortcut: 'Ctrl+F1',
          }}
          data-testid={`${props.testIdPrefix}-ribbon-tabs-only`}
          onClick={toggleTabsOnly}
        >
          <Show when={tabsOnly()} fallback={<CaretUp class="size-3.5" />}>
            <CaretDown class="size-3.5" />
          </Show>
        </Button>
      </div>
      <div
        ref={setRow}
        role="toolbar"
        aria-label={current()?.label}
        data-testid={`${props.testIdPrefix}-ribbon-row`}
        hidden={tabsOnly() && !peek()}
        style={{ height: `${RIBBON_ROW_HEIGHT}px` }}
        class="flex items-stretch overflow-x-auto overflow-y-hidden py-1 pr-8 pl-1.5 [scrollbar-width:thin]"
        classList={{
          'absolute inset-x-0 top-full z-20 border-edge-muted border-b bg-panel shadow-lg':
            tabsOnly() && peek(),
        }}
        onClick={(event) => {
          // A command run from the opened body closes it, as in PowerPoint;
          // a menu or field keeps it open until it is done.
          if (!tabsOnly() || !(event.target instanceof Element)) return;
          const control = event.target.closest('button');
          if (control && !control.hasAttribute('aria-expanded')) setPeek(false);
        }}
      >
        <RibbonLayoutContext.Provider value={layout}>
          {/* Keyed by id: tab lists rebuilt for a new selection must not
              remount the open tab (and lose a field being typed in). */}
          <Show when={current()?.id} keyed>
            {(_id) => untrack(() => current()?.content())}
          </Show>
        </RibbonLayoutContext.Provider>
      </div>
      {props.overlay?.(() => root)}
    </div>
  );
}
