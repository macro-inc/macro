import { AgentSessionProvider } from '@app/features/block-agent/agent-session-provider';
import { AgentComposer } from '@app/features/block-agent/component/AgentComposer';
import { AgentConnections } from '@app/features/block-agent/component/AgentConnections';
import { Transcript } from '@app/features/block-agent/component/Transcript';
import { StaticMarkdownContext } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { UntrackedEntitiesProvider } from '@service-connection/untracked';
import type { FeedAgentSessionProps } from './context/notifications-feed-host';

/**
 * An agent session on a card of the Notifications feed: its transcript as the
 * session shows it, resting at its newest message and scrolling inside the
 * card, with the session's own composer under it.
 *
 * A session shown anywhere else tracks itself at the gateway, which lists the
 * reader among its live viewers, and is kept among the sessions they viewed.
 * A card is in view long before the reader opens it, so here it is neither:
 * its transcript still follows the session's own log. Nothing marks it read;
 * showing the row does, as in the list.
 */
export function InboxAgentSession(props: FeedAgentSessionProps) {
  return (
    <UntrackedEntitiesProvider value={true}>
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
    </UntrackedEntitiesProvider>
  );
}
