import type { PipelineMentionItem } from '@core/component/LexicalMarkdown/utils/mentionsUtils';
import { queryReadyGate } from '@queries/gate';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { storageServiceClient } from '@service-storage/client';
import { createLazyMemo } from '@solid-primitives/memo';
import { useQueryClient } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { pipelinesMatching } from './core/pipeline';
import { createPipelineList } from './queries/pipelines';

export type PipelineMentionSource = {
  items: Accessor<PipelineMentionItem[]>;
  /** The first read of the team or its pipelines is in flight. */
  isLoading: Accessor<boolean>;
};

/**
 * The pipelines the viewer can open, for a mention menu. The list is read
 * again each time a menu opens, so a pipeline made or shared since shows.
 */
export function usePipelineMentionSource(
  searchTerm: Accessor<string>,
  enabled: Accessor<boolean>
): PipelineMentionSource {
  const team = useCurrentTeamQuery(enabled);
  const teamId = () =>
    enabled() && queryReadyGate(team) ? team.data?.team.id : undefined;
  const list = createPipelineList(
    { storage: storageServiceClient, client: useQueryClient() },
    teamId
  );
  const items = createLazyMemo((): PipelineMentionItem[] => {
    const listed = list.pipelines();
    if (!enabled() || !listed) return [];
    return pipelinesMatching(listed, searchTerm()).map((pipeline) => ({
      kind: 'pipeline',
      id: pipeline.id,
      data: { id: pipeline.id, name: pipeline.name },
    }));
  });
  return {
    items,
    isLoading: () => enabled() && (team.isLoading || list.loading()),
  };
}
