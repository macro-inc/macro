import { DiffStats } from '@app/components/diff-view';
import ArrowLeftIcon from '@icon/system/regular/arrow-left.svg';
import ArrowsInSimpleIcon from '@icon/system/regular/arrows-in-simple.svg';
import ArrowsOutSimpleIcon from '@icon/system/regular/arrows-out-simple.svg';
import GitBranchIcon from '@icon/system/regular/git-branch.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { pullRequestNumber } from '../core/pull-request';

/** Linked PR metadata and totals, expanded-pane title, and pane actions. */
export function ChangesHeader(props: {
  mobile?: boolean;
  /** The pane fills the width; the session is off screen. */
  spotlit: boolean;
  /** `head → base`, when known. */
  range: string | undefined;
  /** The linked pull request, opened from the branch range and number. */
  pullRequestUrl: string | undefined;
  pullRequestTitle?: string;
  changeCounts?: { additions: number; deletions: number };
  onViewPullRequest: (event: MouseEvent) => void;
  /**
   * The host opens the pull request in Macro: the metadata is a button, as
   * other Macro items are. Otherwise it is a link to GitHub.
   */
  pullRequestOpensInApp?: boolean;
  onSpotlight?: () => void;
  onClose: () => void;
}) {
  const number = () => {
    const url = props.pullRequestUrl;
    return url ? pullRequestNumber(url) : undefined;
  };
  return (
    <>
      <Show when={props.mobile}>
        <Button
          aria-label="Back to conversation"
          tooltip="Back to conversation"
          variant="ghost"
          size="icon-sm"
          onClick={props.onClose}
        >
          <ArrowLeftIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Button>
      </Show>
      <div class="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-0.5">
        <Show when={props.spotlit && props.pullRequestTitle}>
          {(title) => (
            <span
              class="min-w-0 max-w-full truncate pt-1 text-sm font-medium text-ink"
              title={title()}
            >
              {title()}
            </span>
          )}
        </Show>
        <div class="flex min-w-0 max-w-full flex-nowrap items-center gap-1 text-xs leading-4">
          <Show
            when={props.pullRequestUrl}
            fallback={
              <Show when={props.range}>
                {(range) => (
                  <span
                    class="flex min-w-0 items-center gap-1 text-ink-subtle"
                    title={range()}
                  >
                    <GitBranchIcon class="size-3.5 shrink-0" />
                    <span class="truncate">{range()}</span>
                  </span>
                )}
              </Show>
            }
          >
            {(url) => (
              // A button when the host opens the pull request in Macro, as
              // other Macro items open (Shift beside, Cmd or Ctrl a new tab);
              // otherwise a GitHub link, opened through the host so the
              // desktop and mobile apps hand it to the system browser.
              <Dynamic
                component={props.pullRequestOpensInApp ? 'button' : 'a'}
                {...(props.pullRequestOpensInApp
                  ? {
                      type: 'button',
                      // Keep focus off this split until the open lands.
                      onMouseDown: (event: MouseEvent) =>
                        event.preventDefault(),
                      onClick: (event: MouseEvent) =>
                        props.onViewPullRequest(event),
                    }
                  : {
                      href: url(),
                      target: '_blank',
                      rel: 'noopener noreferrer',
                      onClick: (event: MouseEvent) => {
                        if (event.button !== 0) return;
                        event.preventDefault();
                        props.onViewPullRequest(event);
                      },
                    })}
                class="inline-flex min-w-0 items-center gap-1 text-ink-subtle underline-offset-2 hover:text-ink hover:underline focus-visible:outline-2 focus-visible:outline-accent"
                aria-label={
                  number()
                    ? `View pull request #${number()}`
                    : 'View pull request'
                }
                title={props.range}
              >
                <Show when={props.range}>
                  {(range) => (
                    <>
                      <span class="truncate">{range()}</span>
                      <span aria-hidden="true" class="shrink-0">
                        ·
                      </span>
                    </>
                  )}
                </Show>
                <span class="shrink-0">
                  {number() ? `#${number()}` : 'Pull request'}
                </span>
              </Dynamic>
            )}
          </Show>
          <Show when={props.changeCounts}>
            {(counts) => (
              <span class="shrink-0 px-1" aria-label="Pull request diff counts">
                <DiffStats
                  additions={counts().additions}
                  deletions={counts().deletions}
                />
              </span>
            )}
          </Show>
        </div>
      </div>
      <Show when={!props.mobile}>
        <Show when={props.onSpotlight}>
          <Button
            aria-label={
              props.spotlit
                ? 'Back to the split'
                : 'Expand changes to the full width'
            }
            tooltip={
              props.spotlit
                ? 'Back to the split'
                : 'Expand changes to the full width'
            }
            variant="ghost"
            size="icon-sm"
            aria-pressed={props.spotlit}
            onClick={() => props.onSpotlight?.()}
          >
            {props.spotlit ? (
              <ArrowsInSimpleIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
            ) : (
              <ArrowsOutSimpleIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
            )}
          </Button>
        </Show>
        <Button
          aria-label="Close the changes pane"
          tooltip="Close the changes pane"
          variant="ghost"
          size="icon-sm"
          onClick={() => props.onClose()}
        >
          <XIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
        </Button>
      </Show>
    </>
  );
}
