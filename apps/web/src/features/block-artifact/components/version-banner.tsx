import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Show } from 'solid-js';

/** Shown while an older version is open: back to current, or restore it. */
export function VersionBanner(props: {
  version: number;
  canRestore: boolean;
  restoring: boolean;
  onShowCurrent: () => void;
  onRestore: () => void;
}) {
  return (
    <div class="flex flex-wrap items-center gap-2 border-b border-edge-muted bg-panel px-3 py-2 text-sm text-ink">
      <span class="flex-1 min-w-0">
        {t('artifacts.olderVersion', { number: props.version })}
      </span>
      <Button variant="secondary" size="sm" onClick={props.onShowCurrent}>
        {t('artifacts.showCurrent')}
      </Button>
      <Show when={props.canRestore}>
        <Button size="sm" disabled={props.restoring} onClick={props.onRestore}>
          {t('artifacts.restore')}
        </Button>
      </Show>
    </div>
  );
}
