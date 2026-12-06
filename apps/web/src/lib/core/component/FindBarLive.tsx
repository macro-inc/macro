import { t } from '@app/lib/i18n';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { Button } from '@ui/components/Button';
import { Hotkey } from '@ui/components/Hotkey';
import { Spinner } from '@ui/components/Spinner';
import { type JSX, Show } from 'solid-js';
import { useFindBarField } from './FindBar';

/**
 * Parts for a find bar that finds as the person types
 * (`createLiveFindBarController`), rendered inside `<FindBar>`.
 */

/**
 * How many matches there are, and which one is active once a step moved to
 * one: "41", then "3 of 41"; "50+" while more pages of matches exist; "No
 * matches" once the search finds none. It keeps its room while the first
 * matches load, and shows a step loading the match it moves to.
 */
export function FindBarMatchCount() {
  const { controller } = useFindBarField();
  const typed = () => !!controller.query().trim();
  const hidden = () => !typed() || controller.isPending();
  const total = () => {
    const count = controller.resultsCount();
    return controller.resultsCountIsExact?.() === false
      ? `${count}+`
      : String(count);
  };
  const label = () => {
    if (controller.resultsCount() === 0) return t('findBar.noMatches');
    // The match on screen: a view still revealing the next one names the
    // one it shows until it gets there.
    const index = controller.shownIndex?.() ?? controller.activeIndex();
    if (index === 0) return total();
    return t('findBar.matchPosition', { index, count: total() });
  };
  return (
    <span
      class="flex items-center gap-1 px-1 text-xs text-ink-muted tabular-nums whitespace-nowrap"
      classList={{ invisible: hidden() }}
      aria-live="polite"
      data-find-count
    >
      {/* Its room is kept, so the count never moves as it shows. */}
      <span classList={{ invisible: !controller.isRevealing?.() }}>
        <Spinner decorative size="sm" />
      </span>
      {hidden() ? '' : label()}
    </span>
  );
}

/**
 * Takes what was typed to Search, scoped to the place being found in
 * ("Search in #design"). Only a press moves there; Cmd+Shift+F does the same
 * where the view registers it.
 */
export function FindBarSearchButton(props: {
  /** The place, as the label names it: "#design". */
  scope: string;
  onSearch: (query: string) => void;
}) {
  const { controller } = useFindBarField();
  return (
    <Button
      variant="ghost"
      size="sm"
      fullWidth
      class="justify-between"
      onClick={() => props.onSearch(controller.query().trim())}
    >
      <span class="min-w-0 truncate">
        {t('findBar.searchIn', { scope: props.scope })}
      </span>
      <Hotkey shortcut="shift+cmd+f" theme="subtle" />
    </Button>
  );
}

/**
 * Cmd+G steps to the next match and Cmd+Shift+G to the previous one while the
 * find field (its children) has the focus: elsewhere those keys keep their
 * own meaning, such as Group in a canvas.
 */
export function FindBarStepKeys(props: { children: JSX.Element }) {
  const { controller } = useFindBarField();
  const [attach, scopeId] = useHotkeyDOMScope('find-bar-field');
  registerHotkey({
    scopeId,
    hotkey: 'cmd+g',
    description: () => t('findBar.nextMatch'),
    runWithInputFocused: true,
    keyDownHandler: (event) => {
      controller.next({ repeat: event?.repeat });
      return true;
    },
  });
  registerHotkey({
    scopeId,
    hotkey: 'shift+cmd+g',
    description: () => t('findBar.previousMatch'),
    runWithInputFocused: true,
    keyDownHandler: (event) => {
      controller.previous({ repeat: event?.repeat });
      return true;
    },
  });
  return (
    <div ref={attach} class="contents">
      {props.children}
    </div>
  );
}
