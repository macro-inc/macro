import { t } from '@app/lib/i18n';
import LockIcon from '@icon/system/regular/lock-simple.svg';
import { Button } from '@ui';

/** The Share dialog's Copy private link, with what makes the link private. */
export function CopyPrivateLinkRow(props: { onCopy: () => void }) {
  return (
    <div class="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
      <p class="min-w-0 flex-1 text-sm text-ink-muted">
        {t('privateLinks.rowDescription')}
      </p>
      <Button variant="secondary" onClick={() => props.onCopy()}>
        <LockIcon class="size-4" />
        <span>{t('privateLinks.copyPrivateLink')}</span>
      </Button>
    </div>
  );
}
