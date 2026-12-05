/**
 * PowerPoint's KeyTips on the ribbon: tap Alt (or press F10) and each tab
 * shows its letter; type it to open the tab, whose commands then show
 * theirs, and a command that opens a menu shows the menu's. Escape goes back
 * a level; another Alt tap, a click, or any other key puts them away.
 */

import {
  createEffect,
  createSignal,
  For,
  on,
  onCleanup,
  onMount,
  Show,
} from 'solid-js';
import { Portal } from 'solid-js/web';
import { match } from 'ts-pattern';
import {
  assignKeyTips,
  type KeyTipLevel,
  type KeyTipState,
  matchKeyTip,
  nextKeyTipState,
  preferredKeyTip,
  TAB_KEYTIPS,
} from '../../core/keytips';

interface Badge {
  element: HTMLElement;
  tip: string;
  x: number;
  y: number;
}

const CONTROLS = 'button, input, [role="combobox"], [role^="menuitem"]';

function visible(element: HTMLElement) {
  const rect = element.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0 && !element.closest('[hidden]');
}

function labelOf(element: HTMLElement) {
  return (
    element.getAttribute('aria-label') ??
    element.textContent?.trim() ??
    ''
  ).replace(/…$/, '');
}

/** The controls a level's KeyTips go on, outermost only, in reading order. */
function controlsIn(container: Element | null | undefined): HTMLElement[] {
  if (!container) return [];
  const all = [...container.querySelectorAll<HTMLElement>(CONTROLS)].filter(
    (el) => visible(el) && !el.matches(':disabled')
  );
  return all.filter(
    (el) => !all.some((other) => other !== el && other.contains(el))
  );
}

/** The ribbon menu opened last (menus are portaled to the page). */
function openMenu() {
  const menus = [
    ...document.querySelectorAll<HTMLElement>('[data-ribbon-menu]'),
  ].filter(visible);
  return menus.at(-1);
}

export function KeyTips(props: {
  /** The ribbon (`pptx-toolbar`). */
  ribbon: () => HTMLElement | undefined;
}) {
  const [state, setState] = createSignal<KeyTipState>({ t: 'off' });
  const [badges, setBadges] = createSignal<Badge[]>([]);
  const send = (event: Parameters<typeof nextKeyTipState>[1]) =>
    setState((s) => nextKeyTipState(s, event));

  const targets = (
    level: KeyTipLevel
  ): { element: HTMLElement; tip: string }[] => {
    const ribbon = props.ribbon();
    const elements = match(level)
      .with('tabs', () =>
        [
          ...(ribbon?.querySelectorAll<HTMLElement>('[role="tab"]') ?? []),
        ].filter(visible)
      )
      .with('commands', () =>
        controlsIn(ribbon?.querySelector('[data-testid="pptx-ribbon-row"]'))
      )
      .with('menu', () => controlsIn(openMenu()))
      .exhaustive();
    const tips =
      level === 'tabs'
        ? assignKeyTips(
            elements.map(labelOf),
            (_, i) =>
              TAB_KEYTIPS[
                elements[i].dataset.testid?.replace('pptx-tab-', '') ?? ''
              ]
          )
        : assignKeyTips(elements.map(labelOf), preferredKeyTip);
    return elements.map((element, i) => ({ element, tip: tips[i] }));
  };

  // Badges sit under their controls, measured once the level has drawn (a
  // tab's commands, a menu opening); a level with nothing to show ends.
  let frame = 0;
  const measure = (level: KeyTipLevel, tries: number) => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (state().t !== level) return;
      const found = targets(level);
      if (found.length === 0 && tries > 0) return measure(level, tries - 1);
      if (found.length === 0) return send({ t: 'close' });
      setBadges(
        found.map(({ element, tip }) => {
          const rect = element.getBoundingClientRect();
          return {
            element,
            tip,
            x: rect.left + rect.width / 2,
            y: rect.bottom - 6,
          };
        })
      );
    });
  };
  createEffect(
    on(
      () => state().t,
      (level) => {
        cancelAnimationFrame(frame);
        setBadges([]);
        if (level !== 'off') measure(level, 20);
      }
    )
  );
  onCleanup(() => cancelAnimationFrame(frame));

  /** Runs the control a KeyTip names and goes where it leads. */
  const activate = (level: KeyTipLevel, element: HTMLElement) => {
    const field =
      element instanceof HTMLInputElement ||
      element.getAttribute('role') === 'combobox';
    if (level === 'tabs') {
      element.click();
      send({ t: 'opened', level: 'commands' });
    } else if (field) {
      send({ t: 'close' });
      element.focus();
      if (element instanceof HTMLInputElement) element.select();
    } else if (element.hasAttribute('aria-haspopup')) {
      element.click();
      send({ t: 'opened', level: 'menu' });
    } else {
      send({ t: 'close' });
      element.click();
    }
  };

  /** KeyTips start only for the editor that has the keyboard (or none has it). */
  const ownsKeyboard = () => {
    const active = document.activeElement;
    if (!active || active === document.body) return true;
    if (active.closest('[role="dialog"]')) return false;
    return !!props.ribbon()?.parentElement?.contains(active);
  };

  // Alt alone, pressed and let go with no other key between, toggles them.
  let altTap = false;
  const onKeyDown = (e: KeyboardEvent) => {
    const current = state();
    const lone = !e.ctrlKey && !e.metaKey && !e.shiftKey;
    if (e.key === 'Alt') {
      altTap = lone && (current.t !== 'off' || ownsKeyboard());
      return;
    }
    altTap = false;
    if (current.t === 'off') {
      if (e.key === 'F10' && lone && !e.altKey && ownsKeyboard()) {
        e.preventDefault();
        e.stopImmediatePropagation();
        send({ t: 'toggle' });
      }
      return;
    }
    if (['Shift', 'Control', 'Meta'].includes(e.key)) return;
    if (e.key === 'Escape' && current.t === 'menu') {
      // The menu closes on its own Escape.
      send({ t: 'back' });
      return;
    }
    const letter = e.key.length === 1 && /[a-z0-9]/i.test(e.key);
    if (!letter && !['Escape', 'Backspace', 'F10'].includes(e.key)) {
      // Arrows, Tab, Enter: back to the keyboard as it was.
      send({ t: 'close' });
      return;
    }
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.key === 'Escape') return send({ t: 'back' });
    if (e.key === 'Backspace') return send({ t: 'backspace' });
    if (e.key === 'F10') return send({ t: 'close' });
    const typed = current.typed + e.key.toUpperCase();
    // Read from the page now, not the badges: a key typed before a level's
    // badges draw (fast typists) still finds its control.
    const shown = targets(current.t);
    const found = matchKeyTip(
      shown.map((b) => b.tip),
      typed
    );
    match(found)
      .with({ kind: 'exact' }, ({ index }) =>
        activate(current.t, shown[index].element)
      )
      .with({ kind: 'partial' }, () => send({ t: 'type', key: e.key }))
      .with({ kind: 'none' }, () => {})
      .exhaustive();
  };
  const onKeyUp = (e: KeyboardEvent) => {
    if (state().t !== 'off' && e.key !== 'Alt') {
      // Keys KeyTips took never reach the app's hotkeys, on the way up too.
      e.stopImmediatePropagation();
      return;
    }
    if (e.key !== 'Alt' || !altTap) return;
    altTap = false;
    // Keeps the browser's own Alt (its menu) out of it.
    e.preventDefault();
    send({ t: 'toggle' });
  };
  const close = () => {
    if (state().t !== 'off') send({ t: 'close' });
  };
  onMount(() => {
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('keyup', onKeyUp, true);
    window.addEventListener('pointerdown', close, true);
    window.addEventListener('blur', close);
    window.addEventListener('resize', close);
    onCleanup(() => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('keyup', onKeyUp, true);
      window.removeEventListener('pointerdown', close, true);
      window.removeEventListener('blur', close);
      window.removeEventListener('resize', close);
    });
  });

  const typed = () => {
    const s = state();
    return s.t === 'off' ? '' : s.typed;
  };
  return (
    <Show when={badges().length > 0}>
      <Portal>
        <div
          class="pointer-events-none fixed inset-0 z-tool-tip"
          data-testid="pptx-keytips"
          data-level={state().t}
        >
          <For each={badges().filter((b) => b.tip.startsWith(typed()))}>
            {(badge) => (
              <span
                class="absolute -translate-x-1/2 rounded-sm border border-edge-muted bg-ink px-1 font-semibold text-[10px] text-panel leading-4 shadow-sm"
                style={{ left: `${badge.x}px`, top: `${badge.y}px` }}
                data-keytip={badge.tip}
              >
                {badge.tip}
              </span>
            )}
          </For>
        </div>
      </Portal>
    </Show>
  );
}
