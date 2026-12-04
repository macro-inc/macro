import { t } from '@app/lib/i18n';
import Warning from '@icon/system/regular/warning.svg';
import { Tooltip } from '@ui/components/Tooltip';
import { Show } from 'solid-js';

/**
 * The session's agent, running on the person's own computer (macrod), still
 * holds a Macro credential the session has replaced, so its Macro tools are
 * refused until macrod restarts it, which it does before a prompt that finds
 * the agent idle. The live region stays mounted above the composer so the
 * notice is announced when it appears.
 */
export function StaleRuntimeCredentialNotice(props: { stale: boolean }) {
  return (
    <div role="status" aria-live="polite" data-runtime-credential-stale>
      <Show when={props.stale}>
        <div class="flex min-h-8 min-w-0 items-center px-1">
          <Tooltip
            label={t('localRuntime.staleCredentialHint')}
            as="span"
            class="flex min-w-0 flex-1 items-center gap-1.5 text-xs text-ink-muted"
          >
            <Warning aria-hidden="true" class="size-4 shrink-0" />
            <span class="min-w-0">{t('localRuntime.staleCredential')}</span>
          </Tooltip>
        </div>
      </Show>
    </div>
  );
}
