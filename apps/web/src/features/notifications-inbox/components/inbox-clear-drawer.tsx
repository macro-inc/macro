import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import ChecksIcon from '@icon/system/regular/checks.svg';
import { Button } from '@ui';
import { createSignal, For, type JSX, Show } from 'solid-js';
import type { InboxClearChoice } from '../core/inbox-filters';
import {
  clearAllLabel,
  clearByKindLabel,
  clearByKindOptions,
  clearTodayLabel,
  type InboxClearMenuProps,
  InboxClearScope,
} from './inbox-clear-menu';

function DrawerRow(props: { onClick: () => void; children: JSX.Element }) {
  return (
    <button
      type="button"
      class="flex min-h-12 w-full items-center gap-3 px-6 text-left text-base text-ink not-touch:hover:bg-hover"
      onClick={() => props.onClick()}
    >
      {props.children}
    </button>
  );
}

/** The touch counterpart of the clear menu: the same choices in a sheet. */
export function InboxClearDrawer(props: InboxClearMenuProps) {
  const [open, setOpen] = createSignal(false);
  const [trigger, setTrigger] = createSignal<HTMLButtonElement>();
  const choose = (choice: InboxClearChoice) => {
    setOpen(false);
    props.onClear(choice);
  };
  return (
    <MobileDrawer
      side="bottom"
      open={open()}
      onOpenChange={setOpen}
      restoreFocus
      finalFocusEl={trigger()}
    >
      <MobileDrawer.Trigger
        disabled={props.disabled}
        ref={setTrigger}
        as={Button}
        aria-label={t('notificationsInbox.clear')}
        variant="ghost"
        size="icon-md"
        finish="island"
        class="relative z-10 shrink-0"
      >
        <ChecksIcon class="size-6 shrink-0" />
      </MobileDrawer.Trigger>
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          aria-label={t('notificationsInbox.clear')}
          class="max-h-[85vh]"
        >
          <MobileDrawer.Handle class="pb-1" />
          <h2 class="truncate px-6 pb-2 text-lg font-semibold text-ink">
            {t('notificationsInbox.clear')}
          </h2>
          <Show when={props.filteredKinds.length > 0}>
            <p class="-mt-1 flex items-center gap-2 px-6 pb-3 text-sm text-ink-muted">
              <InboxClearScope kinds={props.filteredKinds} iconClass="size-4" />
            </p>
          </Show>
          <MobileDrawer.ScrollBody>
            <DrawerRow onClick={() => choose({ kind: 'today' })}>
              {clearTodayLabel(props)}
            </DrawerRow>
            <DrawerRow onClick={() => choose({ kind: 'all' })}>
              {clearAllLabel(props)}
            </DrawerRow>
            <Show when={clearByKindOptions(props).length > 0}>
              <p class="px-6 pt-4 pb-1 text-sm text-ink-muted">
                {clearByKindLabel(props)}
              </p>
              <For each={clearByKindOptions(props)}>
                {(option) => (
                  <DrawerRow
                    onClick={() =>
                      choose({ kind: 'category', category: option.id })
                    }
                  >
                    {option.icon?.()}
                    <span class="min-w-0 truncate">{option.label}</span>
                  </DrawerRow>
                )}
              </For>
            </Show>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
