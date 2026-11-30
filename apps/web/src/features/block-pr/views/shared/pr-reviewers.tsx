import { CollapsibleSection } from '@app/components/view-shell/CollapsibleSection';
import { t } from '@app/lib/i18n';
import { CheckStateIcon } from '@entity/composed/list-entity/foreign';
import Chat from '@icon/system/regular/chat.svg';
import CircleDashed from '@icon/system/regular/circle-dashed.svg';
import Prohibit from '@icon/system/regular/prohibit.svg';
import { cn, Tooltip } from '@ui';
import { createMemo, createSignal, For, Match, Show, Switch } from 'solid-js';
import { createStore } from 'solid-js/store';
import type {
  PrPageReadModel,
  PrPageReviewer,
} from '../../context/pr-page-read-model';
import { prPageReviewers } from '../../primitives/pr-merge-state';
import type { PrListDensity } from '../../primitives/pr-page-state';
import { orderPrReviewers } from '../../primitives/pr-reviewer-state';
import { PrGithubAvatar } from './pr-header';

function reviewerLabel(state: PrPageReviewer['state']) {
  if (state === 'changes_requested') return t('prPage.changesRequested');
  if (state === 'approved') return t('prPage.approved');
  if (state === 'commented') return t('prPage.commented');
  if (state === 'requested') return t('prPage.reviewerRequested');
  return t('prPage.dismissed');
}

function PrReviewerRow(props: {
  reviewer: PrPageReviewer;
  density?: PrListDensity;
}) {
  const [interaction, setInteraction] = createStore({
    hovered: false,
    focused: false,
  });
  const name = () => props.reviewer.login ?? props.reviewer.githubUserId;
  const label = () => reviewerLabel(props.reviewer.state);
  return (
    <li
      tabIndex={0}
      aria-label={t('prPage.reviewerAccessibleLabel', {
        name: name(),
        state: label(),
      })}
      onMouseEnter={() => setInteraction('hovered', true)}
      onMouseLeave={() => setInteraction('hovered', false)}
      onFocusIn={(event) =>
        setInteraction('focused', event.currentTarget.matches(':focus-visible'))
      }
      onFocusOut={() => setInteraction('focused', false)}
      class={cn(
        'flex min-w-0 items-center gap-2.5 rounded-lg px-2 not-touch:hover:bg-hover focus-visible:bg-hover focus-visible:outline-2 focus-visible:outline-edge-focus',
        props.density === 'touch' ? 'h-11' : 'h-[30px]'
      )}
    >
      <span class="size-5 shrink-0" aria-hidden="true">
        <Show when={props.reviewer.login}>
          {(login) => <PrGithubAvatar login={login()} size="fill" />}
        </Show>
      </span>
      <span class="inline-flex min-w-0 items-center gap-1.5">
        <span class="min-w-0 truncate text-sm font-medium text-ink">
          {name()}
        </span>
        <Tooltip
          as="span"
          class="size-4 shrink-0 justify-center"
          label={label()}
          placement="right"
          open={interaction.hovered || interaction.focused}
        >
          <span
            class="inline-flex size-4 shrink-0 items-center justify-center"
            aria-hidden="true"
          >
            <Switch>
              <Match when={props.reviewer.state === 'changes_requested'}>
                <CheckStateIcon state="failure" circle size="sm" />
              </Match>
              <Match when={props.reviewer.state === 'approved'}>
                <CheckStateIcon state="success" circle size="sm" />
              </Match>
              <Match when={props.reviewer.state === 'commented'}>
                <Chat class="size-3.5 text-ink-muted" />
              </Match>
              <Match when={props.reviewer.state === 'requested'}>
                <CircleDashed class="size-3.5 text-ink-extra-muted" />
              </Match>
              <Match when={props.reviewer.state === 'dismissed'}>
                <Prohibit class="size-3.5 text-ink-extra-muted" />
              </Match>
            </Switch>
          </span>
        </Tooltip>
      </span>
    </li>
  );
}

export function PrReviewerList(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
}) {
  const reviewers = createMemo(() =>
    orderPrReviewers(prPageReviewers(props.page) ?? [])
  );
  return (
    <ul class="flex min-w-0 flex-col">
      <For each={reviewers()}>
        {(reviewer) => (
          <PrReviewerRow reviewer={reviewer} density={props.density} />
        )}
      </For>
    </ul>
  );
}

export function PrReviewerSection(props: {
  page: PrPageReadModel;
  density?: PrListDensity;
}) {
  const [open, setOpen] = createSignal(true);
  const reviewers = () => prPageReviewers(props.page) ?? [];
  const approved = () =>
    reviewers().filter((reviewer) => reviewer.state === 'approved').length;
  return (
    <CollapsibleSection.Root
      open={open()}
      onOpenChange={setOpen}
      style={{
        '--sidebar-row-height': '1.5rem',
        '--sidebar-item-inset': '0.5rem',
      }}
    >
      <CollapsibleSection.Header>
        <CollapsibleSection.Trigger class="text-sm">
          <span>{t('prPage.reviewers')}</span>
          <CollapsibleSection.Indicator />
          <span class="ml-auto text-xs font-normal text-ink-muted">
            {t('prPage.reviewersProgress', {
              count: approved(),
              total: reviewers().length,
            })}
          </span>
        </CollapsibleSection.Trigger>
      </CollapsibleSection.Header>
      <CollapsibleSection.Content>
        <PrReviewerList page={props.page} density={props.density} />
      </CollapsibleSection.Content>
    </CollapsibleSection.Root>
  );
}
