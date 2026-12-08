import { t } from '@app/lib/i18n';
import BackIcon from '@icon/system/regular/caret-left.svg';
import { Button, cn } from '@ui';
import { type ParentProps, Show } from 'solid-js';
import { Portal } from 'solid-js/web';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';

/**
 * A page pushed inside the composer's sheet, as the app's other drill-in
 * sheets are (the dock's Customize page): a pinned row of Back, the title and
 * an optional Done between the sheet's handle and its scroller, over the
 * page's cards. Without pinned chrome (a gallery), the row sticks instead.
 */
export function PhoneMenuPage(
  props: ParentProps<{
    title: string;
    back?: () => void;
    done?: () => void;
    doneDisabled?: boolean;
    /** The page lays out its own sides, as a search page does. */
    flush?: boolean;
  }>
) {
  const menus = usePhoneComposerMenu();
  const back = () => (props.back ? props.back() : menus.close());
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && event.target instanceof HTMLInputElement)
      event.preventDefault();
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    back();
  };
  const header = (pinned: boolean) => (
    <div
      class={cn(
        'flex items-center gap-2 bg-(--composer-title-surface,var(--color-menu)) pb-2',
        // Inside a padded page the page's sides already inset it.
        (pinned || props.flush) && 'px-4',
        !pinned && 'sticky top-0 z-10'
      )}
      onKeyDown={onKeyDown}
    >
      <Button
        variant="ghost"
        size="icon-lg"
        class="size-11"
        aria-label={t('calendar.composerBack')}
        onClick={back}
      >
        <BackIcon class="size-5" />
      </Button>
      {/* Long titles (German, Finnish) wrap rather than cut off. */}
      <h2 class="min-w-0 flex-1 text-lg font-semibold text-balance wrap-break-word">
        {props.title}
      </h2>
      <Show when={props.done}>
        <Button
          variant="ghost"
          size="lg"
          disabled={props.doneDisabled}
          onClick={props.done}
        >
          {t('calendar.done')}
        </Button>
      </Show>
    </div>
  );
  return (
    <>
      <Show when={menus.headerMount()}>
        {(mount) => <Portal mount={mount()}>{header(true)}</Portal>}
      </Show>
      <Show when={menus.mount()}>
        {(mount) => (
          <Portal mount={mount()}>
            <section
              aria-label={props.title}
              class="flex min-h-0 flex-col gap-4 pb-5"
              classList={{ 'px-5': !props.flush }}
              onKeyDown={onKeyDown}
            >
              <Show when={!menus.headerMount()}>{header(false)}</Show>
              {props.children}
            </section>
          </Portal>
        )}
      </Show>
    </>
  );
}
