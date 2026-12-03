import { t } from '@app/lib/i18n';
import { ScrollArea } from '@core/component/ScrollArea';
import X from '@icon/system/regular/x.svg';
import { Button, Dialog } from '@ui';
import {
  PrChecksGroups,
  type PrChecksOverlayProps,
  PrChecksTabs,
} from './shared/pr-checks-content';

export function PrChecksDialogView(props: PrChecksOverlayProps) {
  return (
    <Dialog
      open
      onOpenChange={props.onOpenChange}
      onCloseAutoFocus={props.onCloseAutoFocus}
      position="center"
      layout="flex"
      animate
      class="w-160 h-[min(45rem,calc(100dvh-10rem))] rounded-xl"
    >
      <div class="shrink-0">
        <div class="flex h-14 items-center justify-between gap-3 pl-5 pr-3">
          <Dialog.Title class="text-base font-semibold text-ink">
            {t('prPage.checks')}
          </Dialog.Title>
          <Dialog.CloseButton
            as={Button}
            size="icon-sm"
            variant="ghost"
            aria-label={t('prPage.close')}
          >
            <X class="size-4 text-ink-muted" />
          </Dialog.CloseButton>
        </div>
        <div class="px-5 pb-3.5">
          <PrChecksTabs {...props} />
        </div>
      </div>
      <ScrollArea.Root class="flex-auto">
        <ScrollArea.Viewport class="flex flex-col px-3 pt-2 pb-6">
          <PrChecksGroups {...props} />
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar />
      </ScrollArea.Root>
    </Dialog>
  );
}
