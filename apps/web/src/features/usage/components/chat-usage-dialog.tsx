import { t } from '@app/lib/i18n';
import { isMobile } from '@core/mobile/isMobile';
import X from '@icon/system/regular/x.svg';
import { Button, Dialog } from '@ui';
import { Show } from 'solid-js';
import type { MeteredChatUsage } from '../core/chat-usage';
import {
  UsageRing,
  usageLabel,
  usageLevelClass,
  usageResetText,
} from './chat-usage-meter';

/**
 * What the usage ring says on touch, where it has no tooltip: how much of the
 * month is used and when it resets, with a way to Settings › Usage. A phone
 * shows it as a bottom drawer the user swipes or taps away.
 */
export function ChatUsageDialog(props: {
  open: boolean;
  usage: MeteredChatUsage;
  onClose: () => void;
  onViewUsage: () => void;
  /** Where focus goes once the dialog has closed. */
  onRestoreFocus: () => void;
}) {
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !open && props.onClose()}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        props.onRestoreFocus();
      }}
      // A phone's drawer spans the screen like every other drawer.
      class={isMobile() ? undefined : 'w-[min(360px,94vw)]'}
    >
      <div
        class="relative flex flex-col gap-4 p-4"
        data-testid="chat-usage-dialog"
      >
        <Dialog.Title class="font-semibold text-ink text-sm">
          {t('aiUsage.dialogTitle')}
        </Dialog.Title>
        <div class="flex items-center gap-3">
          <span class={usageLevelClass(props.usage.level)}>
            <UsageRing usage={props.usage} class="size-10" />
          </span>
          <div class="flex min-w-0 flex-col">
            <Dialog.Description class="text-ink text-sm">
              {props.usage.level === 'out'
                ? usageLabel(props.usage)
                : t('aiUsage.dialogUsed', {
                    percent: Math.round(props.usage.percent),
                  })}
            </Dialog.Description>
            <Show when={usageResetText(props.usage)}>
              {(reset) => <span class="text-ink-muted text-xs">{reset()}</span>}
            </Show>
          </div>
        </div>
        <div class="flex justify-end">
          <Button size="sm" variant="primary" onClick={props.onViewUsage}>
            {t('aiUsage.viewUsage')}
          </Button>
        </div>
        {/* A phone's drawer leaves this out: it closes by its handle. */}
        <Dialog.CloseButton
          as={Button}
          aria-label={t('common.close')}
          tooltip={t('common.close')}
          size="icon-sm"
          variant="ghost"
          class="absolute top-3 right-3"
        >
          <X class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Dialog.CloseButton>
      </div>
    </Dialog>
  );
}
