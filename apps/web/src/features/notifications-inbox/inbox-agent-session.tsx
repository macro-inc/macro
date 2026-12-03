import { AgentSessionProvider } from '@app/features/block-agent/agent-session-provider';
import { AgentComposer } from '@app/features/block-agent/component/AgentComposer';
import { AgentConnections } from '@app/features/block-agent/component/AgentConnections';
import { Transcript } from '@app/features/block-agent/component/Transcript';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { UntrackedEntitiesProvider } from '@service-connection/untracked';
import { createMemo, Show } from 'solid-js';
import type { FeedAgentSessionProps } from './context/notifications-feed-host';

/**
 * An agent session on a card of the Notifications feed: its transcript as the
 * session shows it, resting at its newest message and scrolling inside the
 * card, with the session's own composer under it.
 *
 * A session shown anywhere else tracks itself at the gateway, which lists the
 * reader among its live viewers and brings its frames to anyone but its
 * owner, and is kept among the sessions they viewed. A card is in view long
 * before the reader opens it, so until it is `opened` the session is neither:
 * it reads the session again when its row has news instead. Once opened it is
 * followed live, as the session's own view follows it. Nothing marks it read;
 * showing the row does, as in the list.
 */
export function InboxAgentSession(props: FeedAgentSessionProps) {
  // The row's news reads the session again until the card is opened; from
  // then on it is followed live, and the composer the reader is in stays.
  const reload = createMemo<string>(
    (latest) => (props.opened ? latest : props.revision),
    props.revision
  );
  return (
    <UntrackedEntitiesProvider value={() => !props.opened}>
      <Show when={reload()} keyed>
        <AgentSessionProvider blockId={props.sessionId}>
          <StaticMarkdownContext>
            <div class="flex min-w-0 flex-col gap-2">
              {/* The transcript is a virtual list, which needs a height. */}
              <div class="relative flex h-[min(48rem,70vh)] min-h-0 flex-col">
                <AgentConnections>
                  <Transcript />
                </AgentConnections>
              </div>
              <AgentComposer autofocus={false} />
            </div>
          </StaticMarkdownContext>
        </AgentSessionProvider>
      </Show>
    </UntrackedEntitiesProvider>
  );
}
