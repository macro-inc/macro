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
  /** Height of chrome pinned to the split's bottom edge, which the bar sits above. */
  bottomInset?: number;
  children?: JSX.Element;
}

export const EntitySelectionToolbarModal = (
  props: EntitySelectionToolbarModalProps
) => {
  // Clearing the selection removes the toolbar, so a control of its own that
  // had focus (Clear, or one Escape was pressed on) leaves it on the page, and
  // Tab starts over from the top. A click that doesn't focus the button
  // (Safari, Firefox on macOS) leaves it on the split around the list instead.
  // Either way it goes back to the list, at its highlighted row; focus that
  // has moved elsewhere (the Actions menu) stays.
  let engaged = false;
  onCleanup(() => {
    if (!engaged) return;
    queueMicrotask(() => {
      const list = props.list();
      const active = document.activeElement;
      if (
        !list ||
        (active && active !== document.body && !active.contains(list))
      )
        return;
      list.focus({ preventScroll: true });
    });
  });

  return (
    <ScopedPortal scope="split">
      <Layer depth={2}>
        <div
          class="absolute left-1/2 bottom-16 w-max max-w-[calc(100%-1rem)] -translate-x-1/2"
          style={
            props.bottomInset === undefined
              ? undefined
              : { bottom: `calc(${props.bottomInset}px + 0.5rem)` }
          }
        >
          <div
            class="menu-surface text-sm font-bold flex flex-wrap flex-row items-center gap-2 p-2"
            onPointerDown={() => {
              engaged = true;
            }}
            onFocusIn={() => {
              engaged = true;
            }}
            onFocusOut={(event) => {
              const next = event.relatedTarget;
              if (next instanceof Node && !event.currentTarget.contains(next))
                engaged = false;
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
