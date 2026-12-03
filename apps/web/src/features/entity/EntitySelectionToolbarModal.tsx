import { t } from '@app/lib/i18n';
import { ScopedPortal } from '@core/component/ScopedPortal';
import { TOKENS } from '@core/hotkey/tokens';
import type { EntityData } from '@entity';
import CloseIcon from '@icon/system/regular/x.svg?component-solid';
import { Button, Hotkey, Layer } from '@ui';
import { type JSX, onCleanup, Show } from 'solid-js';

interface EntitySelectionToolbarModalProps {
  multiSelectEntities?: EntityData[];
  /** Native list rows may provide their count without adopting EntityData. */
  selectedCount?: number;
  onClose: VoidFunction;
  onAction?: VoidFunction;
  /** The list the selection is in, where focus goes when the toolbar leaves. */
  list: () => HTMLElement | undefined;
  children?: JSX.Element;
}

export const EntitySelectionToolbarModal = (
  props: EntitySelectionToolbarModalProps
) => {
  // Clearing the selection removes the toolbar, so a control of its own that
  // had focus (Clear, or one Escape was pressed on) leaves it on the page, and
  // Tab starts over from the top. Focus goes back to the list, at its
  // highlighted row; focus that had moved elsewhere (the Actions menu) stays.
  let holdsFocus = false;
  onCleanup(() => {
    const active = document.activeElement;
    if (!holdsFocus || (active && active !== document.body)) return;
    queueMicrotask(() => props.list()?.focus({ preventScroll: true }));
  });

  return (
    <ScopedPortal scope="split">
      <Layer depth={2}>
        <div class="absolute left-1/2 bottom-16 w-max max-w-[calc(100%-1rem)] -translate-x-1/2">
          <div
            class="menu-surface text-sm font-bold flex flex-wrap flex-row items-center gap-2 p-2"
            onFocusIn={() => {
              holdsFocus = true;
            }}
            onFocusOut={(event) => {
              const next = event.relatedTarget;
              if (next instanceof Node && !event.currentTarget.contains(next))
                holdsFocus = false;
            }}
          >
            <Button
              type="button"
              size="icon-md"
              variant="ghost"
              aria-label={t('entityActions.clearSelection')}
              onClick={props.onClose}
            >
              <CloseIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
            </Button>
            <span class="text-ink font-normal flex-1 whitespace-nowrap">
              {t('entityActions.selectedCount', {
                count:
                  props.selectedCount ?? props.multiSelectEntities?.length ?? 0,
              })}
            </span>
            <Show when={props.onAction}>
              <Button
                onClick={props.onAction}
                variant="secondary"
                class="p-1 pl-2 bg-surface"
              >
                <span>{t('entityActions.actions')}</span>
                <Hotkey token={TOKENS.global.commandMenu} theme="subtle" />
              </Button>
            </Show>
            {props.children}
            <Button
              onClick={props.onClose}
              variant="secondary"
              class="p-1 pl-2 bg-surface"
            >
              <span>{t('entityActions.clear')}</span>
              <Hotkey shortcut="escape" theme="subtle" />
            </Button>
          </div>
        </div>
      </Layer>
    </ScopedPortal>
  );
};
