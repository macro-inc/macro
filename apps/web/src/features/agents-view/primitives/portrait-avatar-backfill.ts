import { fireAndForget } from '@core/util/fireAndForget';
import type { ResultAsync } from 'neverthrow';
import { createEffect, on } from 'solid-js';
import type { AgentPortrait } from '../core/agent-portrait';

/** An agent of the viewer's that has no picture of its own yet. */
export type PortraitlessAgent = {
  botId: string;
  portrait: AgentPortrait;
};

/**
 * Gives the viewer's own agents that have no picture their generated face as
 * one, once each per page, so mentions, messages and comments show the face
 * the sidebar does. A failure is left for a later visit.
 */
export function createPortraitAvatarBackfill(options: {
  agents: () => readonly PortraitlessAgent[];
  imageOf: (portrait: AgentPortrait) => ResultAsync<File, unknown>;
  upload: (file: File) => Promise<string>;
  save: (botId: string, avatarUrl: string) => Promise<unknown>;
}) {
  const tried = new Set<string>();

  const fill = async (agent: PortraitlessAgent) => {
    const file = await options.imageOf(agent.portrait);
    if (file.isErr()) return;
    try {
      await options.save(agent.botId, await options.upload(file.value));
    } catch {
      // Left without a picture; the next visit tries again.
    }
  };

  // A server write following data the app loaded: an external system.
  createEffect(
    on(options.agents, (agents) => {
      for (const agent of agents) {
        if (tried.has(agent.botId)) continue;
        tried.add(agent.botId);
        fireAndForget(fill(agent), 'agents-view');
      }
    })
  );
}
