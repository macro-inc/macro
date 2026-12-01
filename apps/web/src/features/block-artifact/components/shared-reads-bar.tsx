import { t } from '@app/lib/i18n';
import { Button } from '@ui';

/** Under the header, for the owner: shared reads wait for their approval. */
export function SharedReadsBar(props: { count: number; onReview: () => void }) {
  return (
    <div
      role="status"
      class="flex flex-wrap items-center gap-2 border-b border-edge-muted bg-panel px-3 py-2 text-sm text-ink"
    >
      <span class="flex-1 min-w-0">
        {t('artifactAccess.pendingBar', { count: props.count })}
      </span>
      <Button variant="secondary" size="sm" onClick={props.onReview}>
        {t('artifactAccess.review')}
      </Button>
    </div>
  );
}
