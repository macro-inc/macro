import { t } from '@app/lib/i18n';
import CursorIcon from '@icon/system/regular/cursor.svg';
import { Button } from '@ui/components/Button';
import { createUniqueId, onMount } from 'solid-js';

/**
 * Asked over the picture when someone watching clicks, taps or types on it:
 * taking over stops the agent, so it is never done by a stray click.
 */
export function TakeOverPrompt(props: {
  agentName: string;
  onTakeOver: () => void;
  onCancel: () => void;
}) {
  const titleId = createUniqueId();
  let takeControl: HTMLButtonElement | undefined;
  // Where the keyboard was (the picture's field, after a key): back there on Cancel.
  const returnFocus =
    document.activeElement instanceof HTMLElement
      ? document.activeElement
      : undefined;

  // A button takes focus without raising a touch screen's keyboard, and
  // Escape then reaches the prompt rather than the picture's field.
  onMount(() => takeControl?.focus({ preventScroll: true }));

  const cancel = () => {
    props.onCancel();
    if (returnFocus?.isConnected) returnFocus.focus({ preventScroll: true });
  };

  return (
    <div class="pointer-events-none absolute inset-0 z-20 flex items-center justify-center p-3">
      <div
        role="dialog"
        aria-labelledby={titleId}
        data-screen-take-over-prompt=""
        // Its keys are its own: the app's hotkeys (which listen first) stand down.
        data-owns-keyboard=""
        class="menu-surface pointer-events-auto flex w-full max-w-80 flex-col gap-3 p-4"
        onKeyDown={(event) => {
          // The keys here are the prompt's, never the app's hotkeys.
          event.stopPropagation();
          // A held Enter (the key that opened it) would repeat on Take control and click it.
          if (event.repeat && event.key === 'Enter') event.preventDefault();
          if (event.key !== 'Escape') return;
          event.preventDefault();
          cancel();
        }}
      >
        <div class="flex flex-col gap-1">
          <h2 id={titleId} class="text-sm font-semibold text-ink">
            {t('agentScreen.takeControlQuestion')}
          </h2>
          <p class="text-sm text-ink-muted">
            {t('agentScreen.takeControlDescription', {
              name: props.agentName,
            })}
          </p>
        </div>
        <div class="flex justify-end gap-2">
          <Button size="sm" variant="ghost" onClick={cancel}>
            {t('agentScreen.cancel')}
          </Button>
          <Button
            ref={takeControl}
            size="sm"
            variant="primary"
            onClick={() => props.onTakeOver()}
          >
            <CursorIcon class="size-4" />
            {t('agentScreen.takeControl')}
          </Button>
        </div>
      </div>
    </div>
  );
}
