import { t } from '@app/lib/i18n';
import ArrowsClockwiseIcon from '@icon/system/regular/arrows-clockwise.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';

/**
 * The footer of a reply whose draft a session wrote: that it did, which opens
 * its suggestion when it has one, and a way to have it rewritten.
 */
export function DraftOriginBar(props: {
  onOpenSuggestion?: () => void;
  onRewrite(): void;
  rewriteDisabled?: boolean;
}) {
  return (
    <div
      class="flex min-w-0 items-center gap-2 py-1.5 pr-2 pl-2 text-sm"
      data-draft-origin
    >
      <Show
        when={props.onOpenSuggestion}
        fallback={
          <span class="inline-flex shrink-0 items-center gap-1.5 px-2 text-violet-ink">
            <SparkleIcon class="size-3.5" aria-hidden="true" />
            {t('suggestions.draftedByMacro')}
          </span>
        }
      >
        {(open) => (
          <Button
            variant="ghost"
            size="sm"
            class="shrink-0 text-violet-ink"
            tooltip={t('suggestions.openDraftSuggestion')}
            onClick={() => open()()}
          >
            <SparkleIcon class="size-3.5" aria-hidden="true" />
            {t('suggestions.draftedByMacro')}
          </Button>
        )}
      </Show>
      <Button
        variant="ghost"
        size="sm"
        class="ml-auto"
        tooltip={t('suggestions.rewriteDraftHint')}
        disabled={props.rewriteDisabled}
        onClick={props.onRewrite}
      >
        <ArrowsClockwiseIcon class="size-3.5" />
        {t('suggestions.rewriteDraft')}
      </Button>
    </div>
  );
}
