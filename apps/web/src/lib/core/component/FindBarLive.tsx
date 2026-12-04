import { t } from '@app/lib/i18n';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { Button } from '@ui/components/Button';
import { Hotkey } from '@ui/components/Hotkey';
import type { JSX } from 'solid-js';
import { useFindBarField } from './FindBar';

/**
 * Parts for a find bar that finds as the person types
 * (`createLiveFindBarController`), rendered inside `<FindBar>`.
 */

/**
 * How many matches there are, and which one is active once a step moved to
 * one: "41", then "3/41". It keeps its room while the first matches load.
 */
export function FindBarMatchCount() {
  const { controller } = useFindBarField();
  const hidden = () => !controller.query().trim() || controller.isPending();
  const label = () =>
    controller.activeIndex() === 0
      ? t('findBar.matchCount', { count: controller.resultsCount() })
      : t('findBar.matchPosition', {
          index: controller.activeIndex(),
          count: controller.resultsCount(),
        });
  return (
    <span
      class="px-1 text-xs text-ink-muted tabular-nums whitespace-nowrap"
      classList={{ invisible: hidden() }}
      aria-label={hidden() ? undefined : label()}
    >
      {controller.activeIndex() === 0
        ? controller.resultsCount()
        : `${controller.activeIndex()}/${controller.resultsCount()}`}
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
    keyDownHandler: () => {
      controller.next();
      return true;
    },
  });
  registerHotkey({
    scopeId,
    hotkey: 'shift+cmd+g',
    description: () => t('findBar.previousMatch'),
    runWithInputFocused: true,
    keyDownHandler: () => {
      controller.previous();
      return true;
    },
  });
  return (
    <div ref={attach} class="contents">
      {props.children}
    </div>
  );
}
