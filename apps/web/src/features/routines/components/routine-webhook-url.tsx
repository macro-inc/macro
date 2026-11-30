import { formatLocale, t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { writeClipboardData } from '@core/util/dataTransfer';
import CopyIcon from '@icon/system/regular/copy.svg';
import { Button, CopyButton, Input } from '@ui';
import {
  createMemo,
  createRenderEffect,
  Match,
  on,
  Show,
  Switch,
} from 'solid-js';
import type { RoutineWebhookState } from '../core/webhook';

async function copy(text: string) {
  const copied = await writeClipboardData({ 'text/plain': text });
  if (!copied) toast.failure(t('routineWebhooks.copyFailed'));
  return copied;
}

/** How to call the URL, for the person to paste into a terminal or script. */
function curlExample(url: string, secret: string) {
  return `curl -X POST '${url}' \\\n  -H 'Authorization: Bearer ${secret}' \\\n  -H 'Content-Type: application/json' \\\n  --data '{"status": "failed", "service": "api"}'`;
}

function day(iso: string) {
  return new Date(iso).toLocaleDateString(formatLocale());
}

function CopyRow(props: { label: string; copyLabel: string; value: string }) {
  return (
    <div class="flex min-w-0 gap-2">
      <Input
        readOnly
        value={props.value}
        aria-label={props.label}
        class="min-w-0 font-mono text-xs"
        onFocus={(event) => event.currentTarget.select()}
      />
      <CopyButton
        aria-label={props.copyLabel}
        tooltip={props.copyLabel}
        variant="secondary"
        size="sm"
        icon={<CopyIcon class="size-3.5" />}
        onClick={() => copy(props.value)}
      >
        {t('routineWebhooks.copy')}
      </CopyButton>
    </div>
  );
}

/**
 * A webhook trigger's URL and the secret a sender presents as a bearer token:
 * made once the routine is saved, the secret shown only right after it is
 * made, then replaced or deleted.
 */
export function RoutineWebhookUrl(props: {
  /** Undefined until the routine is saved with a webhook trigger. */
  state: RoutineWebhookState | undefined;
  /** Webhooks are off for the person, so the trigger never runs. */
  off?: boolean;
}) {
  // Loads once per saved panel: the state changes with every read, but
  // a reload would drop the secret shown since the last one.
  const saved = createMemo(() => props.state !== undefined);
  createRenderEffect(
    on(saved, (saved) => {
      if (saved) props.state?.load();
    })
  );
  return (
    <div class="grid min-w-0 gap-2">
      <span class="text-xs font-medium text-ink-muted">
        {t('routineWebhooks.url')}
      </span>
      <Switch>
        <Match when={props.off}>
          <p class="text-xs text-ink-muted">{t('routineWebhooks.off')}</p>
        </Match>
        <Match when={!props.state}>
          <p class="text-xs text-ink-muted">{t('routineWebhooks.unsaved')}</p>
        </Match>
        <Match when={props.state?.created}>
          {(created) => (
            // The secret is on screen here: keep it out of session replay.
            <div class="ph-no-capture grid min-w-0 gap-2">
              <CopyRow
                label={t('routineWebhooks.url')}
                copyLabel={t('routineWebhooks.copyUrl')}
                value={created().url}
              />
              <span class="text-xs font-medium text-ink-muted">
                {t('routineWebhooks.secret')}
              </span>
              <CopyRow
                label={t('routineWebhooks.secret')}
                copyLabel={t('routineWebhooks.copySecret')}
                value={created().secret}
              />
              <div class="grid gap-0.5 text-xs text-ink-muted">
                <p>{t('routineWebhooks.secretOnce')}</p>
                <p>
                  {t('routineWebhooks.sendIn')}{' '}
                  <code class="font-mono">Authorization: Bearer</code>
                </p>
                <p>
                  {t('routineWebhooks.jsonAs')}{' '}
                  <code class="font-mono">trigger.item.webhook.json</code>
                </p>
              </div>
              <div class="grid min-w-0 gap-1">
                <div class="flex items-center justify-between text-xs font-medium text-ink-muted">
                  {t('routineWebhooks.example')}
                  <CopyButton
                    aria-label={t('routineWebhooks.copyExample')}
                    tooltip={t('routineWebhooks.copyExample')}
                    size="sm"
                    variant="ghost"
                    icon={<CopyIcon class="size-3.5" />}
                    onClick={() =>
                      copy(curlExample(created().url, created().secret))
                    }
                  >
                    {t('routineWebhooks.copy')}
                  </CopyButton>
                </div>
                <pre class="max-h-40 min-w-0 overflow-auto whitespace-pre-wrap wrap-anywhere rounded-lg border border-edge-frame bg-control px-3 py-2 font-mono text-xs text-ink">
                  {curlExample(created().url, created().secret)}
                </pre>
              </div>
            </div>
          )}
        </Match>
        <Match when={props.state?.webhook}>
          {(webhook) => (
            <div class="flex flex-wrap items-center gap-2">
              <span class="min-w-0 flex-1 text-xs text-ink-muted">
                <Show
                  when={webhook().lastUsedAt}
                  fallback={t('routineWebhooks.madeUnused', {
                    made: day(webhook().createdAt),
                  })}
                >
                  {(used) =>
                    t('routineWebhooks.madeUsed', {
                      made: day(webhook().createdAt),
                      used: day(used()),
                    })
                  }
                </Show>
              </span>
              <Button
                variant="secondary"
                size="sm"
                disabled={props.state?.pending}
                onClick={() => props.state?.create()}
              >
                {t('routineWebhooks.newUrl')}
              </Button>
              <Button
                variant="danger-ghost"
                size="sm"
                disabled={props.state?.pending}
                onClick={() => props.state?.remove()}
              >
                {t('routineWebhooks.deleteUrl')}
              </Button>
            </div>
          )}
        </Match>
        <Match when={props.state?.webhook === null}>
          <div class="flex flex-wrap items-center gap-2">
            <p class="min-w-0 flex-1 text-xs text-ink-muted">
              {t('routineWebhooks.none')}
            </p>
            <Button
              variant="secondary"
              size="sm"
              disabled={props.state?.pending}
              onClick={() => props.state?.create()}
            >
              {t('routineWebhooks.createUrl')}
            </Button>
          </div>
        </Match>
      </Switch>
      <Show when={props.state?.failed}>
        <p role="alert" class="text-xs text-failure">
          {t('routineWebhooks.failed')}
        </p>
      </Show>
    </div>
  );
}
