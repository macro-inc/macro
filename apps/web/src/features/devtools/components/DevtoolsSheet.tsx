import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import { PillTabs } from '@components/app/mobile/PillTabs';
import { SheetGroup } from '@components/app/mobile/SheetGroup';
import { SheetRow } from '@components/app/mobile/SheetRow';
import XIcon from '@icon/system/regular/x.svg';
import { Button } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';
import type { DevtoolsTab } from '../core/tab';
import { DevtoolsTabBody } from './DevtoolsTabBody';

/**
 * Devtools on a touch device: a full-screen sheet over the app. It shows the
 * tabs that work at phone width, where the floating window shows them all.
 */
export function DevtoolsSheet(props: {
  /** Every defined tab. The sheet picks the ones it shows. */
  tabs: readonly DevtoolsTab[];
  open: boolean;
  onClose: () => void;
}) {
  const [selected, setSelected] = createSignal<string>();

  const tabs = createMemo(() =>
    props.tabs
      .filter((tab) => tab.phone === true && (tab.available?.() ?? true))
      .sort((a, b) => a.order - b.order)
  );

  // One list for the pill strip, so a pill keeps its element while it stays.
  const pills = createMemo(() =>
    tabs().map((tab) => ({ value: tab.id, label: tab.title }))
  );

  // The selected tab can stop being available: fall back to the first.
  const shown = () => tabs().find((tab) => tab.id === selected()) ?? tabs()[0];

  return (
    <MobileDrawer
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
      side="bottom"
      closeOnOutsidePointerStrategy="pointerdown"
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          data-testid="devtools-sheet"
          aria-label="Devtools"
          targetHeight={100}
          maxHeight={100}
          class="overflow-hidden"
        >
          <MobileDrawer.Handle class="pb-1" />
          <header class="flex shrink-0 items-center justify-between gap-2 pb-3 pl-5 pr-3 pt-1">
            <h1 class="text-lg font-semibold text-ink">Devtools</h1>
            <MobileDrawer.Close
              as={Button}
              variant="ghost"
              size="icon-sm"
              aria-label="Close devtools"
              class="size-11 rounded-full bg-ink/6"
            >
              <XIcon class="size-5" />
            </MobileDrawer.Close>
          </header>
          <Show
            when={tabs().length > 0}
            fallback={
              <SheetGroup class="mx-3">
                <SheetRow>
                  No devtools tab is available on this device.
                </SheetRow>
              </SheetGroup>
            }
          >
            <div class="flex h-10 shrink-0">
              <PillTabs
                scrollable
                contentClass="px-5"
                items={pills()}
                value={shown()?.id}
                onChange={setSelected}
              />
            </div>
            {/* The tab scrolls itself, as it does in the window. */}
            <div class="flex min-h-0 flex-1 flex-col pt-3">
              <Show when={shown()} keyed>
                {(tab) => <DevtoolsTabBody tab={tab} />}
              </Show>
            </div>
          </Show>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
