import { ScrollArea } from '@core/component/ScrollArea';
import type { ChannelParticipant } from '@queries/channel/types';

import { type Accessor, createSignal, Show } from 'solid-js';
import { Virtualizer } from 'virtua/solid';
import { ParticipantsEmptyState } from './ParticipantsEmptyState';
import { ParticipantsListItem } from './ParticipantsListItem';

export function ParticipantsList(props: {
  participants: Accessor<ChannelParticipant[]>;
  searchQuery: Accessor<string>;
  currentUserId?: string;
  editable: boolean;
  onParticipantClick: (
    participantId: string,
    event: MouseEvent
  ) => void | Promise<void>;
  onRemoveParticipant: (participantId: string) => void;
}) {
  const [scrollRoot, setScrollRoot] = createSignal<HTMLDivElement>();

  return (
    <ScrollArea.Root class="h-full w-full" aria-label="Participants list">
      <ScrollArea.Viewport ref={setScrollRoot} class="h-full flex-auto">
        <div>
          <Show
            when={props.participants().length > 0}
            fallback={
              <ParticipantsEmptyState searchQuery={props.searchQuery()} />
            }
          >
            <div class="px-2 py-1">
              <Virtualizer
                data={props.participants()}
                scrollRef={scrollRoot()}
                startMargin={4}
              >
                {(participant) => (
                  <ParticipantsListItem
                    participant={participant}
                    currentUserId={props.currentUserId}
                    editable={props.editable}
                    onClick={(event) =>
                      props.onParticipantClick(participant.user_id, event)
                    }
                    onRemove={() =>
                      props.onRemoveParticipant(participant.user_id)
                    }
                  />
                )}
              </Virtualizer>
            </div>
          </Show>
        </div>
      </ScrollArea.Viewport>
      <ScrollArea.Scrollbar />
    </ScrollArea.Root>
  );
}
