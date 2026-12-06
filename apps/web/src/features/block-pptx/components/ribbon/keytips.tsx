/**
 * PowerPoint's KeyTips on the ribbon (Windows and Linux; PowerPoint for Mac
 * has none): tap Alt (or press F10) and each tab
 * shows its letter; type it to open the tab, whose commands then show
 * theirs, and a command that opens a menu shows the menu's. Escape goes back
 * a level; another Alt tap, a click, or any other key puts them away.
 */

import { IS_MAC } from '@core/constant/isMac';
import { createSolidMachine } from '@macro-inc/machine/solid';
import { createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { match } from 'ts-pattern';
import {
  assignKeyTips,
  type KeyTipLevel,
  type KeyTipState,
  keyTipsDef,
  matchKeyTip,
  preferredKeyTip,
  TAB_KEYTIPS,
} from '../../core/keytips';

interface Badge {
  element: HTMLElement;
  tip: string;
  x: number;
  y: number;
}

const CONTROLS = 'button, input, select, [role="combobox"], [role^="menuitem"]';

function visible(element: HTMLElement) {
  const rect = element.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0 && !element.closest('[hidden]');
}

/** A text field or list: a KeyTip puts the keyboard in it, not a click. */
function isField(element: HTMLElement) {
  if (element instanceof HTMLSelectElement) return true;
  if (element.getAttribute('role') === 'combobox') return true;
  return (
    element instanceof HTMLInputElement &&
    !['checkbox', 'radio', 'button'].includes(element.type)
  );
}

function labelOf(element: HTMLElement) {
  const label =
    element.getAttribute('aria-label') ??
    (element instanceof HTMLInputElement
      ? element.closest('label')?.textContent
      : element.textContent);
  return (label ?? '').trim().replace(/…$/, '');
}

/** The controls a level's KeyTips go on, outermost only, in reading order. */
function controlsIn(container: Element | null | undefined): HTMLElement[] {
  if (!container) return [];
  const bounds = container.getBoundingClientRect();
  const all = [...container.querySelectorAll<HTMLElement>(CONTROLS)].filter(
    (el) => {
      if (!visible(el)) return false;
      // Scrolled out of the row: no badge over the slide.
      const rect = el.getBoundingClientRect();
      return rect.right > bounds.left && rect.left < bounds.right;
    }
  );
  return all.filter(
    (el) => !all.some((other) => other !== el && other.contains(el))
  );
}

/** The ribbon menu opened last (menus are portaled to the page). */
function openMenu() {
  return [...document.querySelectorAll<HTMLElement>('[data-ribbon-menu]')]
    .filter(visible)
    .at(-1);
}

export function KeyTips(props: {
  /** The ribbon (`pptx-toolbar`). */
  ribbon: () => HTMLElement | undefined;
}) {
  // Letters typed toward a two-letter KeyTip: they change every key, so they
  // stay out of the machine's state (whose scopes measure the badges).
  const [typed, setTyped] = createSignal('');
  const [badges, setBadges] = createSignal<Badge[]>([]);

  const elementsFor = (level: KeyTipLevel): HTMLElement[] => {
    const ribbon = props.ribbon();
    return match(level)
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
  };

  /** A level's badges, assigned once: the letters shown are the ones that work. */
  const measure = (level: KeyTipLevel): Badge[] => {
    const elements = elementsFor(level);
    const labels = elements.map(labelOf);
    const tips = match(level)
      .with('tabs', () =>
        assignKeyTips(
          labels,
          (_, i) =>
            TAB_KEYTIPS[
              elements[i].dataset.testid?.replace('pptx-tab-', '') ?? ''
            ]
        )
      )
      .with('commands', 'menu', () => assignKeyTips(labels, preferredKeyTip))
      .exhaustive();
    return elements.flatMap((element, i) => {
      if (!tips[i] || element.matches(':disabled')) return [];
      const rect = element.getBoundingClientRect();
      return [
        {
          element,
          tip: tips[i],
          x: rect.left + rect.width / 2,
          y: rect.bottom - 6,
        },
      ];
    });
  };

  /**
   * Each level's scope: draw its badges once it has rendered (a tab's
   * commands, a menu opening), and end KeyTips if it has none.
   */
  const showLevel =
    (level: KeyTipLevel) =>
    (_: KeyTipState, dispatch: (event: { t: 'close' }) => void) => {
      setTyped('');
      let tries = 20;
      let frame = 0;
      const tick = () => {
        const found = measure(level);
        if (found.length > 0) setBadges(found);
        else if (tries-- > 0) frame = requestAnimationFrame(tick);
        else dispatch({ t: 'close' });
      };
      frame = requestAnimationFrame(tick);
      return () => {
        cancelAnimationFrame(frame);
        setBadges([]);
      };
    };
  const machine = createSolidMachine({
    initial: { t: 'off' } as KeyTipState,
    def: keyTipsDef,
    scopes: {
      tabs: showLevel('tabs'),
      commands: showLevel('commands'),
      menu: showLevel('menu'),
    },
  });
  const level = (): KeyTipLevel | undefined => {
    const s = machine.state();
    return s.t === 'off' ? undefined : s.t;
  };

  /** Runs the control a KeyTip names and goes where it leads. */
  const activate = (at: KeyTipLevel, element: HTMLElement) => {
    if (at === 'tabs') {
      // The open tab already shows (and a second click would close it in
      // Show tabs only).
      const row = props
        .ribbon()
        ?.querySelector<HTMLElement>('[data-testid="pptx-ribbon-row"]');
      const open = element.getAttribute('aria-selected') === 'true';
      if (!open || row?.hidden) element.click();
      machine.dispatch({ t: 'opened', level: 'commands' });
    } else if (isField(element)) {
      machine.dispatch({ t: 'close' });
      element.focus();
      if (element instanceof HTMLInputElement) element.select();
    } else if (element.hasAttribute('aria-haspopup')) {
      element.click();
      machine.dispatch({ t: 'opened', level: 'menu' });
    } else {
      machine.dispatch({ t: 'close' });
      element.click();
    }
  };

  /**
   * Whether this editor has the keyboard: focus is in it, or on the page
   * after the last click landed in it (so of two editors, one answers).
   */
  let lastPointerInside = true;
  const editorRoot = () => props.ribbon()?.parentElement;
  const ownsKeyboard = () => {
    const active = document.activeElement;
    if (!active || active === document.body) return lastPointerInside;
    if (active.closest('[role="dialog"]')) return false;
    return !!editorRoot()?.contains(active);
  };

  // Alt alone, pressed and let go with nothing else between (no key, no
  // click or drag), toggles them.
  let altTap = false;
  /** Keys KeyTips took: their key-ups are taken too. */
  const taken = new Set<string>();
  const take = (e: KeyboardEvent) => {
    e.preventDefault();
    e.stopImmediatePropagation();
    taken.add(e.code);
  };
  const onLetter = (at: KeyTipLevel, key: string) => {
    // A key typed before the level's badges drew still finds its control.
    const shown = badges().length > 0 ? badges() : measure(at);
    const next = typed() + key.toUpperCase();
    match(
      matchKeyTip(
        shown.map((b) => b.tip),
        next
      )
    )
      .with({ kind: 'exact' }, ({ index }) =>
        activate(at, shown[index].element)
      )
      .with({ kind: 'partial' }, () => setTyped(next))
      .with({ kind: 'none' }, () => {})
      .exhaustive();
  };
  const onKeyDown = (e: KeyboardEvent) => {
    // PowerPoint for Mac has no KeyTips, and Option is a typing key there.
    if (IS_MAC) return;
    const at = level();
    const modified = e.ctrlKey || e.metaKey || e.altKey;
    if (e.key === 'Alt') {
      altTap =
        !e.ctrlKey && !e.metaKey && !e.shiftKey && (!!at || ownsKeyboard());
      return;
    }
    altTap = false;
    if (!at) {
      if (e.key === 'F10' && !modified && !e.shiftKey && ownsKeyboard()) {
        take(e);
        machine.dispatch({ t: 'toggle' });
      }
      return;
    }
    if (['Shift', 'Control', 'Meta'].includes(e.key)) return;
    if (e.key === 'Escape' && at === 'menu') {
      // The menu closes on its own Escape; KeyTips go back to the commands.
      machine.dispatch({ t: 'back' });
      return;
    }
    const letter = e.key.length === 1 && /[a-z0-9]/i.test(e.key);
    const special = ['Escape', 'Backspace'].includes(e.key);
    const f10 = e.key === 'F10' && !e.shiftKey;
    if (modified || !(letter || special || f10)) {
      // Arrows, Tab, Enter, shortcuts: back to the keyboard as it was.
      machine.dispatch({ t: 'close' });
      return;
    }
    take(e);
    match(e.key)
      .with('F10', () => machine.dispatch({ t: 'close' }))
      .with('Backspace', () => setTyped((t) => t.slice(0, -1)))
      .with('Escape', () =>
        typed() ? setTyped('') : machine.dispatch({ t: 'back' })
      )
      .otherwise((key) => onLetter(at, key));
  };
  const onKeyUp = (e: KeyboardEvent) => {
    if (IS_MAC) return;
    if (taken.delete(e.code)) {
      e.stopImmediatePropagation();
      return;
    }
    if (e.key !== 'Alt' || !altTap) return;
    altTap = false;
    // Keeps the browser's own Alt (its menu) out of it.
    e.preventDefault();
    machine.dispatch({ t: 'toggle' });
  };
  const close = () => {
    altTap = false;
    if (level()) machine.dispatch({ t: 'close' });
  };
  // A scrolled row or menu moves its controls: the badges follow them.
  const follow = () =>
    setBadges((shown) =>
      shown.map((badge) => {
        const rect = badge.element.getBoundingClientRect();
        return { ...badge, x: rect.left + rect.width / 2, y: rect.bottom - 6 };
      })
    );
  const onPointerDown = (e: PointerEvent) => {
    lastPointerInside =
      e.target instanceof Node && !!editorRoot()?.contains(e.target);
    close();
  };
  onMount(() => {
    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('keyup', onKeyUp, true);
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('blur', close);
    window.addEventListener('resize', close);
    window.addEventListener('scroll', follow, true);
    onCleanup(() => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('keyup', onKeyUp, true);
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('blur', close);
      window.removeEventListener('resize', close);
      window.removeEventListener('scroll', follow, true);
    });
  });

  return (
    <Show when={badges().length > 0}>
      <Portal>
        <div
          class="pointer-events-none fixed inset-0 z-tool-tip"
          data-testid="pptx-keytips"
          data-level={level()}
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
