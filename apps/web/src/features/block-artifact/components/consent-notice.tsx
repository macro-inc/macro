import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { Show } from 'solid-js';
import type { ConsentState } from '../bridge/session';

/**
 * Where consent stands, over the page. An embed never opens a dialog over
 * the document that holds it: it shows this with Review while a request
 * waits. After Not now, the page keeps showing its own data and shared
 * reads, and Review asks again.
 */
export function ConsentNotice(props: {
  host: 'page' | 'embed';
  state: ConsentState;
  onReview: () => Promise<boolean>;
}) {
  const shown = () =>
    props.state === 'declined' ||
    (props.host === 'embed' && props.state === 'pending');
  return (
    <Show when={shown()}>
      <div class="pointer-events-auto absolute inset-x-2 bottom-2 flex items-center justify-between gap-3 rounded-md border border-edge-muted bg-panel px-3 py-2 text-sm shadow-md">
        <span class="min-w-0 text-ink-muted">
          {props.state === 'pending'
            ? t('artifacts.consentWaiting')
            : t('artifacts.consentDeclined')}
        </span>
        <Button
          type="button"
          variant="secondary"
          size="sm"
          onClick={() =>
            fireAndForget(props.onReview(), 'artifact-consent-review')
          }
        >
          {t('artifacts.consentReview')}
        </Button>
      </div>
    </Show>
  );
}
