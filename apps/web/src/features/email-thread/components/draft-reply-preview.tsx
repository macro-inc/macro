import { t } from '@app/lib/i18n';
import Trash from '@icon/system/regular/trash.svg';
import { Button } from '@ui';

/**
 * A saved reply shown under the message it answers, where touch devices have
 * no inline composer. Tapping its text reopens the draft; the trash beside it
 * deletes the draft without opening it.
 */
export function DraftReplyPreview(props: {
  text: string;
  deleting: boolean;
  onOpen: () => void;
  onDelete: () => void;
}) {
  return (
    <div class="flex w-full min-h-11 items-center gap-2">
      <button
        type="button"
        class="flex min-w-0 flex-1 items-center gap-2 self-stretch py-2 text-left text-sm"
        onClick={() => props.onOpen()}
      >
        <span class="shrink-0 font-medium text-warning">Draft</span>
        <span class="ph-no-capture min-w-0 flex-1 truncate text-ink-muted">
          {props.text || 'No text yet'}
        </span>
      </button>
      <Button
        variant="ghost"
        size="icon-sm"
        class="-mr-2 shrink-0"
        aria-label={t('emailThread.deleteDraft')}
        disabled={props.deleting}
        onClick={() => props.onDelete()}
      >
        <Trash class="size-4 shrink-0 text-ink-extra-muted" />
      </Button>
    </div>
  );
}
