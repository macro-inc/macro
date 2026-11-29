import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import {
  PrChecksGroups,
  type PrChecksOverlayProps,
  PrChecksTabs,
} from '../shared/pr-checks-content';

export function PrChecksSheet(props: PrChecksOverlayProps) {
  const total = () =>
    Object.values(props.groups).reduce((sum, checks) => sum + checks.length, 0);
  return (
    <MobileDrawer
      open
      onOpenChange={props.onOpenChange}
      onFinalFocus={props.onCloseAutoFocus}
      restoreFocus
      noOutsidePointerEvents
    >
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content
          maxHeight={100}
          opaque
          class="gap-4 overflow-hidden rounded-[2.5rem] px-4 [--mobile-sheet-radius:2.5rem]"
        >
          <MobileDrawer.Handle class="pb-0">
            <div class="h-1.25 w-9 rounded-full bg-ink/15" />
          </MobileDrawer.Handle>
          <div class="flex shrink-0 flex-col gap-4">
            <div class="flex items-center justify-between gap-3 px-3">
              <MobileDrawer.Title class="text-base font-semibold text-ink">
                {t('prPage.checks')}
              </MobileDrawer.Title>
              <span class="text-sm text-ink-extra-muted">
                {t('prPage.checksPassedSummary', {
                  count: props.groups.passed.length,
                  total: total(),
                })}
              </span>
            </div>
            <PrChecksTabs {...props} sheet />
          </div>
          <MobileDrawer.ScrollBody class="rounded-none pb-[max(1.75rem,var(--mobile-sheet-safe-padding))]">
            <PrChecksGroups {...props} sheet />
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}
