import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import { ScrollArea } from '@core/component/ScrollArea';
import CaretLeft from '@icon/system/regular/caret-left.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import {
  type PrChecksContentProps,
  PrChecksGroups,
  type PrChecksOverlayProps,
  PrChecksTabs,
} from '../shared/pr-checks-content';

import { PrChecksSummary } from '../shared/pr-checks-summary';
/** The same checks content also renders as a nested view of the Details drawer. */
export function PrChecksSheetBody(
  props: PrChecksContentProps & { onBack?: () => void }
) {
  return (
    <>
      <MobileDrawer.Handle class="pt-4 pb-6" />
      <div class="flex shrink-0 flex-col gap-4">
        <div class="flex items-center justify-between gap-3 px-3">
          <Show when={props.onBack}>
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={t('prPage.backToDetails')}
              onClick={props.onBack}
            >
              <CaretLeft class="size-5" />
            </Button>
          </Show>
          <MobileDrawer.Title class="min-w-0 flex-1 text-base font-semibold text-ink">
            {t('prPage.checks')}
          </MobileDrawer.Title>
          <PrChecksSummary checks={Object.values(props.groups).flat()} />
        </div>
        <PrChecksTabs {...props} sheet />
      </div>
      <ScrollArea.Root class="flex-auto">
        <ScrollArea.Viewport as={MobileDrawer.ScrollBody} class="rounded-none">
          <div class="flex min-h-full flex-col pb-4">
            <PrChecksGroups {...props} sheet />
          </div>
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar />
      </ScrollArea.Root>
    </>
  );
}

export function PrChecksSheet(props: PrChecksOverlayProps) {
  return (
    <MobileDrawer
      open
      onOpenChange={props.onOpenChange}
      onFinalFocus={props.onCloseAutoFocus}
      restoreFocus
      noOutsidePointerEvents
      snapPoints={[0, 0.5, 1]}
      defaultSnapPoint={0.5}
      allowSkippingSnapPoints={false}
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.FixedContent
          targetHeight={100}
          maxHeight={100}
          fitSnapPoint
          opaque
          class="gap-4 overflow-hidden rounded-[2.5rem] px-4 [--mobile-sheet-radius:2.5rem]"
        >
          <PrChecksSheetBody {...props} />
        </MobileDrawer.FixedContent>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
