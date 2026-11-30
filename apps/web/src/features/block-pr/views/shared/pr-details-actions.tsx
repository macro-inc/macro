import { MobileDrawer } from '@app/components/app/mobile/MobileDrawer';
import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import FileDashed from '@icon/system/regular/file-dashed.svg';
import XCircle from '@icon/system/regular/x-circle.svg';
import { Button } from '@ui';
import { Match, Show, Switch } from 'solid-js';
import { usePrPage } from '../../context/pr-page-context';
import type { PrPageReadModel } from '../../context/pr-page-read-model';
import type { PrActionKey } from '../../primitives/create-pr-actions';
import { prLifecycleStatus } from '../../primitives/pr-page-state';
import { PrMergeButton } from './pr-merge-box';

/** The first Details group owns lifecycle writes; generic entity actions stay separate. */
export function PrDetailsActions(props: {
  page: PrPageReadModel;
  onAction: () => void;
}) {
  const { actions } = usePrPage();
  const flow = useFlow();
  const status = () => prLifecycleStatus(props.page.pullRequest);
  const available = () =>
    status() !== 'merged' &&
    actions.changeState.run &&
    actions.changeState.available();
  const run = (key: PrActionKey) => {
    if (
      !available() ||
      actions.pending() ||
      !actions.changeState.availableFor(key)
    )
      return;
    props.onAction();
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
              size="sheet"
              fullWidth
              onAction={props.onAction}
            />
          </Match>
          <Match
            when={
              status() === 'draft' &&
              actions.changeState.availableFor('ready-for-review')
            }
          >
            <Button
              size="sheet"
              fullWidth
              disabled={actions.pending()}
              onClick={() => run('ready-for-review')}
            >
              {t('prPage.readyForReview')}
            </Button>
          </Match>
          <Match
            when={
              status() === 'closed' &&
              actions.changeState.availableFor('reopen')
            }
          >
            <Button
              size="sheet"
              fullWidth
              disabled={actions.pending()}
              onClick={() => run('reopen')}
            >
              {t('prPage.reopen')}
            </Button>
          </Match>
        </Switch>
        <Show when={actions.changeState.availableFor('convert-to-draft')}>
          <MobileDrawer.Item
            disabled={actions.pending()}
            onClick={() => run('convert-to-draft')}
          >
            <FileDashed class="size-5" />
            {t('prPage.convertToDraft')}
          </MobileDrawer.Item>
        </Show>
        <Show when={actions.changeState.availableFor('close')}>
          <MobileDrawer.Item
            disabled={actions.pending()}
            onClick={() => run('close')}
          >
            <XCircle class="size-5" />
            {t('prPage.close')}
          </MobileDrawer.Item>
        </Show>
      </MobileDrawer.Section>
    </Show>
  );
}
