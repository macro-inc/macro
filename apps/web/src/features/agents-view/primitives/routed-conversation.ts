import { createEffect, on } from 'solid-js';
import type { AgentConversationTarget } from '../core/recent-conversations';

type FollowRoutedConversationOptions = {
  /** The conversation the pane's current entry names, if any. */
  route: () => AgentConversationTarget | undefined;
  /** Whether `id` is the conversation already on screen (an adopted session id counts). */
  shows: (id: string) => boolean;
  select: (conversation: AgentConversationTarget) => void;
  clear: () => void;
};

/**
 * Keeps the open conversation on the one the route names, including on Back
 * and Forward.
 *
 * The first run is not deferred: on Back the workspace can mount while its
 * split still reports the entry being left (the split mirrors the router's
 * entry after the new view mounts), so the route may already have changed
 * from the one the selection started from.
 */
export function followRoutedConversation(
  options: FollowRoutedConversationOptions
): void {
  createEffect(
    on(
      () => {
        const conversation = options.route();
        return conversation && `${conversation.type}:${conversation.id}`;
      },
      () => {
        const conversation = options.route();
        if (!conversation) {
          options.clear();
          return;
        }
        if (options.shows(conversation.id)) return;
        options.select(conversation);
      }
    )
  );
}
