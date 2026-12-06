import { t } from '@app/lib/i18n';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import SearchIcon from '@icon/system/regular/magnifying-glass.svg';
import { Button } from '@ui';
import { type JSX, onCleanup, onMount, type ParentProps } from 'solid-js';

/** Search chrome shared by list views, with room for view-specific input and controls. */
export function MobileListSearchField(
  props: ParentProps<{ trailing?: JSX.Element; onCancel(): void }>
) {
  return (
    <div class="flex w-full min-w-0 items-center gap-2">
      <MobileHeader.Island class="min-w-0 flex-1 gap-2 pr-1">
        <SearchIcon
          aria-hidden="true"
          class="size-4 shrink-0 text-ink-extra-muted"
        />
        {props.children}
        {props.trailing}
      </MobileHeader.Island>
      <MobileHeader.Island class="!px-1">
        <Button variant="ghost" size="sm" onClick={props.onCancel}>
          {t('common.cancel')}
        </Button>
      </MobileHeader.Island>
    </div>
  );
}

/** Back from a hardware keyboard works after Search has blurred the field too. */
export function useMobileListSearchEscape(options: {
  input(): HTMLInputElement | undefined;
  onLeave(): void;
}) {
  onMount(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      const input = options.input();
      // Android Back arrives as Escape while the input is focused. A menu
      // or sheet with focus handles its own Escape.
      if (event.isComposing || event.keyCode === 229 || !input?.isConnected)
        return;
      if (event.target !== input && event.target !== document.body) return;
      event.preventDefault();
      options.onLeave();
    };
    document.addEventListener('keydown', onKeyDown);
    onCleanup(() => document.removeEventListener('keydown', onKeyDown));
  });
}
