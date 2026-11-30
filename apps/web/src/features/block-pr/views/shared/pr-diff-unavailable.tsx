import { t } from '@app/lib/i18n';
import { getAllowedHttpUrl } from '@core/util/url';
import ArrowSquareOut from '@icon/system/regular/arrow-square-out.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';

/** An explained unavailable diff and a known external destination, without retry fiction. */
export function PrDiffUnavailable(props: {
  reason: string;
  url?: string | null;
}) {
  return (
    <div class="flex flex-col items-center justify-center gap-3 px-3 py-8 text-sm text-ink-muted">
      <p>{props.reason}</p>
      <Show when={getAllowedHttpUrl(props.url)}>
        {(url) => (
          <Button
            as="a"
            href={url()}
            target="_blank"
            rel="noreferrer"
            variant="secondary"
            size="sm"
          >
            {t('prPage.openGithub')}
            <ArrowSquareOut class="size-4" />
          </Button>
        )}
      </Show>
    </div>
  );
}
