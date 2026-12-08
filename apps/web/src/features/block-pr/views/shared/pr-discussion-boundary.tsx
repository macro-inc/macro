import { t } from '@app/lib/i18n';
import { useFlow } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button } from '@ui';
import { Match, type ParentProps, Switch } from 'solid-js';
import type { PrDiscussionReadState } from '../../context/pr-page-context';

/** Keep discussion loading and retry inside its section, not the PR page. */
export function PrDiscussionBoundary(
  props: ParentProps<{ state?: PrDiscussionReadState }>
) {
  const flow = useFlow();
  const retry = () => {
    const state = props.state;
    if (state) {
      fireAndForget(
        flow.task('pr.discussion.retry', () => state.retry()),
        'pr-discussion'
      );
    }
  };
  return (
    <Switch fallback={props.children}>
      <Match when={props.state?.status() === 'pending'}>
        <div role="status" class="py-3 text-sm text-ink-muted">
          {t('prPage.loadingDiscussion')}
        </div>
      </Match>
      <Match when={props.state?.status() === 'error'}>
        <div
          role="alert"
          class="flex flex-col items-start gap-3 py-3 text-sm text-ink-muted"
        >
          <span>{t('prPage.discussionLoadError')}</span>
          <Button size="sm" variant="secondary" onClick={retry}>
            {t('prPage.retry')}
          </Button>
        </div>
      </Match>
    </Switch>
  );
}
