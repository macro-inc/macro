import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { sheetActionClasses } from '@components/app/mobile/SheetFooter';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import { usePrPage } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import type { PrActionKey } from '../../primitives/create-pr-actions';
import { prLifecycleStatus } from '../../primitives/pr-page-state';
import { PrMergeButton } from './pr-merge-box';

/** Details keeps only the state-appropriate primary control. */
export function PrDetailsActions(props: {
  page: PrPageReadModel;
  onAction: () => void;
}) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const status = () => prLifecycleStatus(props.page.pullRequest);
  const available = () =>
    !!actions.changeState.run &&
    actions.changeState.available() &&
    (status() === 'open' ||
      (status() === 'draft' &&
        actions.changeState.availableFor('ready-for-review')) ||
      (status() === 'closed' && actions.changeState.availableFor('reopen')));
  const run = (key: PrActionKey) => {
    if (
      !available() ||
      actions.pending() ||
      !actions.changeState.availableFor(key)
    )
      return;
    props.onAction?.();
    fireAndForget(
      flow.task('pr.change-state', async () => {
        await actions.changeState.run?.(key);
      }),
      'pr-change-state'
    );
  };

  return (
    <Show when={available()}>
      <MobileDrawer.Section aria-label={t('prPage.stateActions')}>
        <Switch>
          <Match when={status() === 'open'}>
            <PrMergeButton
              page={props.page}
              fullWidth
              onAction={props.onAction}
            />
          </Match>
          <Match when={status() === 'draft'}>
            <Button
              size="lg"
              class={sheetActionClasses()}
              fullWidth
              disabled={actions.pending()}
              onClick={() => run('ready-for-review')}
            >
              {t('prPage.readyForReview')}
            </Button>
          </Match>
          <Match when={status() === 'closed'}>
            <Button
              size="lg"
              class={sheetActionClasses()}
              fullWidth
              disabled={actions.pending()}
              onClick={() => run('reopen')}
            >
              {t('prPage.reopen')}
            </Button>
          </Match>
        </Switch>
      </MobileDrawer.Section>
    </Show>
  );
}
