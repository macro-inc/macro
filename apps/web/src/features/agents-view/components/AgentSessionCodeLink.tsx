import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { SessionCodeDetails } from '../core/session-code-details';
import { SessionCodeIcon } from './session-code-icon/session-code-icon';

/** A coding session's PR (a link) or branch, as one glyph at the row's end. */
export function AgentSessionCodeLink(props: {
  details: SessionCodeDetails;
  onOpenPullRequest: (event: MouseEvent) => void;
}) {
  const statusLabel = () =>
    match(props.details.pullRequest?.status)
      .with('open', () => 'Open')
      .with('draft', () => 'Draft')
      .with('merged', () => 'Merged')
      .with('closed', () => 'Closed')
      .otherwise(() => undefined);

  return (
    <Show
      when={props.details.pullRequest}
      fallback={
        <Show when={props.details.branch}>
          <span
            data-agent-code-link
            class="pointer-events-none relative flex shrink-0"
          >
            <SessionCodeIcon details={props.details} />
          </span>
        </Show>
      }
    >
      {(pr) => (
        <a
          data-agent-code-link
          href={pr().url}
          target="_blank"
          rel="noreferrer"
          class="pointer-events-auto relative flex shrink-0 rounded-sm focus-visible:outline-2 focus-visible:outline-accent"
          aria-label={`Open pull request #${pr().number}${statusLabel() ? `, ${statusLabel()}` : ''} on GitHub`}
          onMouseDown={(event) => event.preventDefault()}
          onClick={(event) => {
            event.stopPropagation();
            event.preventDefault();
            props.onOpenPullRequest(event);
          }}
        >
          <SessionCodeIcon details={props.details} />
        </a>
      )}
    </Show>
  );
}
