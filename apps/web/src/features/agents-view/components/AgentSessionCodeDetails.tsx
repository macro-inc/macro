import { t } from '@app/lib/i18n';
import { useSplitNavigationHandler } from '@core/util/useSplitNavigationHandler';
import GitBranchIcon from '@icon/system/regular/git-branch.svg';
import GitMergeIcon from '@icon/system/regular/git-merge.svg';
import GitPullRequestIcon from '@icon/system/regular/git-pull-request.svg';
import { cn } from '@ui';
import type { JSX } from 'solid-js';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { SessionCodeDetails } from '../core/session-code-details';

export function AgentSessionCodeDetails(props: {
  details: SessionCodeDetails;
  /** Open the pull request the way an entity opens: click, Shift or Cmd. */
  onOpenPullRequest: (event: MouseEvent) => void;
  /** Hover or focus on the pull request: warm what opening it needs. */
  onPullRequestIntent?: () => void;
  /** Status indicator to render at the start of the details line. */
  statusIndicator?: JSX.Element;
}) {
  const context = () =>
    [props.details.repository, props.details.branch]
      .filter(Boolean)
      .join(' · ');
  const statusLabel = () =>
    match(props.details.pullRequest?.status)
      .with('open', () => t('agentsView.pullRequestOpen'))
      .with('draft', () => t('agentsView.pullRequestDraft'))
      .with('merged', () => t('agentsView.pullRequestMerged'))
      .with('closed', () => t('agentsView.pullRequestClosed'))
      .otherwise(() => undefined);
  // The number is an identifier, so it is passed as text to skip digit grouping.
  const pullRequestLabel = (number: string) => {
    const status = statusLabel();
    return status
      ? t('agentsView.openPullRequestWithStatus', { number, status })
      : t('agentsView.openPullRequest', { number });
  };
  const statusClass = () =>
    match(props.details.pullRequest?.status)
      .with('open', () => 'text-success')
      .with('merged', () => 'text-note')
      .with('closed', () => 'text-failure')
      .otherwise(() => 'text-ink-extra-muted');

  // A button, not a link: the pull request opens as other Macro items do
  // (in place, beside on Shift, a new tab on Cmd), not on GitHub. It sits
  // beside the row's own button, so its click stays off the row.
  const openHandlers = useSplitNavigationHandler<HTMLButtonElement>((event) => {
    event.stopPropagation();
    props.onOpenPullRequest(event);
  });

  return (
    <span
      data-agent-code-details
      class="flex min-w-0 items-center gap-1.5 text-xs leading-4 text-ink-extra-muted"
    >
      {props.statusIndicator}
      <Show when={props.details.pullRequest}>
        {(pr) => (
          <button
            type="button"
            class="pointer-events-auto relative inline-flex shrink-0 items-center gap-1.5 rounded-sm hover:underline focus-visible:outline-2 focus-visible:outline-accent"
            aria-label={pullRequestLabel(String(pr().number))}
            onPointerEnter={() => props.onPullRequestIntent?.()}
            onFocus={() => props.onPullRequestIntent?.()}
            {...openHandlers}
          >
            <Show
              when={pr().status === 'merged'}
              fallback={
                <GitPullRequestIcon
                  aria-hidden="true"
                  class={cn('size-3.5 shrink-0', statusClass())}
                />
              }
            >
              <GitMergeIcon
                aria-hidden="true"
                class="size-3.5 shrink-0 text-note"
              />
            </Show>
            <span class="tabular-nums">#{pr().number}</span>
          </button>
        )}
      </Show>
      <Show when={context()}>
        <Show
          when={props.details.pullRequest}
          fallback={
            <GitBranchIcon aria-hidden="true" class="size-3.5 shrink-0" />
          }
        >
          <span aria-hidden="true">·</span>
        </Show>
        <span class="truncate">{context()}</span>
      </Show>
    </span>
  );
}
