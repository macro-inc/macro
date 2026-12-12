import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import EmptyStateNoAccessGraphic from '@design/empty-state-no-access.svg';
import { Button, EmptyStatePanel } from '@ui';
import { Match, onMount, Show, Switch } from 'solid-js';
import { CrmListError, CrmListSkeleton } from './list-state';

type CrmAccessBack = { label: string; onBack: () => void; focus: boolean };

function CrmAccessBackButton(props: CrmAccessBack) {
  let button: HTMLButtonElement | undefined;
  onMount(() => {
    if (props.focus) button?.focus();
  });
  return (
    <Button
      ref={button}
      variant="ghost"
      size="sm"
      onClick={() => props.onBack()}
    >
      {props.label}
    </Button>
  );
}

/**
 * Access can come back while this shows: it reads access again as it opens
 * (at most every half minute), and Try again always reads.
 */
export function CrmAccessDenied(props: {
  back?: CrmAccessBack;
  onRetry: () => Promise<unknown>;
  onRecheck: (() => void) | undefined;
}) {
  onMount(() => props.onRecheck?.());
  return (
    <EmptyStatePanel
      centered
      topSpacerClass="grow-[0.5] basis-0 mobile:basis-0"
      graphic={EmptyStateNoAccessGraphic}
      title={t('crm.accessDenied')}
      description={t('crm.accessDeniedHelp')}
      primaryActionContent={
        <>
          <Show when={props.back}>
            {(back) => (
              <CrmAccessBackButton
                label={back().label}
                onBack={back().onBack}
                focus={back().focus}
              />
            )}
          </Show>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => fireAndForget(props.onRetry(), 'crm')}
          >
            {t('crm.tryAgain')}
          </Button>
        </>
      }
    />
  );
}

/** A cold deep link waits for proof; only a proven denial shows the denied state. */
export function CrmAccessFallback(props: {
  state: 'pending' | 'allowed' | 'denied' | 'error';
  onRetry: () => Promise<unknown>;
  onRecheck: (() => void) | undefined;
  back?: CrmAccessBack;
}) {
  return (
    <Switch fallback={<CrmListSkeleton label={t('common.loading')} />}>
      <Match when={props.state === 'denied'}>
        <CrmAccessDenied
          back={props.back}
          onRetry={props.onRetry}
          onRecheck={props.onRecheck}
        />
      </Match>
      <Match when={props.state === 'error'}>
        <CrmListError onRetry={props.onRetry} />
      </Match>
    </Switch>
  );
}
