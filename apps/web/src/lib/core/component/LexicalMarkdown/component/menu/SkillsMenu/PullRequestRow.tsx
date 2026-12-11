import type { GithubPullRequestEntity } from '@entity';
import GitPullRequest from '@icon/system/regular/git-pull-request.svg';
import { cn, TruncatedText } from '@ui';
import { createEffect } from 'solid-js';

export function PullRequestRow(props: {
  item: GithubPullRequestEntity;
  selected: boolean;
  onSelect: () => void;
  onHover: () => void;
}) {
  let ref: HTMLDivElement | undefined;
  createEffect(() => {
    if (props.selected) ref?.scrollIntoView({ block: 'nearest' });
  });
  const label = () =>
    `${props.item.metadata.owner}/${props.item.metadata.repo} #${props.item.metadata.number}`;
  return (
    <div
      ref={ref}
      class={cn('flex items-center gap-2 p-1.5 mx-1.5 rounded-md', {
        'bg-ink/5': props.selected,
      })}
      onPointerDown={(event) => event.preventDefault()}
      onMouseDown={(event) => event.preventDefault()}
      onMouseMove={props.onHover}
      onClick={(event) => {
        event.stopPropagation();
        props.onSelect();
      }}
    >
      <GitPullRequest class="size-4 shrink-0 text-ink-muted" />
      <div class="min-w-0">
        <TruncatedText class="block text-sm text-ink" text={props.item.name} />
        <TruncatedText class="block text-xs text-ink-muted" text={label()} />
      </div>
    </div>
  );
}
