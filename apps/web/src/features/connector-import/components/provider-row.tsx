import { t } from '@app/lib/i18n';
import CheckCircleIcon from '@icon/system/regular/check-circle.svg';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import type { ImportProvider } from '../core/providers';

export type ProviderRowState =
  /** Connections are still loading; no action is offered yet. */
  | 'unknown'
  | 'disconnected'
  | 'connecting'
  | 'connected'
  /** Connected, but the connection does not provide what the import reads. */
  | 'connected-no-import';

/** One app in the import dialog: connect it, then import with the agent. */
export function ProviderRow(props: {
  provider: ImportProvider;
  state: ProviderRowState;
  /** Another action is running; hold this row's buttons. */
  disabled?: boolean;
  onConnect(): void;
  onImport(): void;
}) {
  return (
    <li class="flex items-center gap-3 py-2.5">
      <span class="flex size-9 shrink-0 items-center justify-center rounded-full bg-dialog">
        <Dynamic
          component={props.provider.icon}
          class="size-5 text-ink"
          aria-hidden="true"
        />
      </span>
      <span class="min-w-0 flex-1">
        <span class="flex items-center gap-1.5 text-sm font-medium text-ink">
          {props.provider.name}
          <Show
            when={
              props.state === 'connected' ||
              props.state === 'connected-no-import'
            }
          >
            <CheckCircleIcon
              aria-hidden={false}
              class="size-3.5 text-success"
              aria-label={t('connectorImport.connected')}
            />
          </Show>
        </span>
        <span class="block truncate text-xs text-ink-muted">
          {props.provider.detail}
        </span>
      </span>
      <Show
        when={props.state === 'connected'}
        fallback={
          <Show when={props.state !== 'connected-no-import'}>
            <Button
              variant="secondary"
              size="sm"
              disabled={
                props.disabled ||
                props.state === 'unknown' ||
                props.state === 'connecting'
              }
              aria-label={t('connectorImport.connectNamed', {
                name: props.provider.name,
              })}
              onClick={() => props.onConnect()}
            >
              {props.state === 'connecting'
                ? t('connectorImport.connecting')
                : t('connectorImport.connect')}
            </Button>
          </Show>
        }
      >
        <Button
          variant="primary"
          size="sm"
          disabled={props.disabled}
          aria-label={t('connectorImport.importFromNamed', {
            name: props.provider.name,
          })}
          onClick={() => props.onImport()}
        >
          <SparkleIcon
            class="size-3 touch:size-6 shrink-0 pointer-events-none"
            aria-hidden="true"
          />
          {t('connectorImport.import')}
        </Button>
      </Show>
    </li>
  );
}
