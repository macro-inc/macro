import { canEditPipeline, type Pipeline } from './pipeline';

export type PipelineMenuItem =
  | 'open-in-split'
  | 'open-in-tab'
  | 'rename'
  | 'copy-link'
  | 'share'
  | 'trash';

/**
 * A pipeline's actions, grouped in the order a project row's menu lists
 * them, limited to what the viewer may do: editors rename, only the owner
 * trashes. A phone has no splits and the web app no tabs.
 */
export function pipelineMenuItems(
  pipeline: Pipeline,
  where: { splits: boolean; tabs: boolean }
): PipelineMenuItem[][] {
  const open: PipelineMenuItem[] = [];
  if (where.splits) open.push('open-in-split');
  if (where.tabs) open.push('open-in-tab');
  const groups: PipelineMenuItem[][] = [
    open,
    canEditPipeline(pipeline) ? ['rename'] : [],
    ['copy-link', 'share'],
    pipeline.grant === 'owner' ? ['trash'] : [],
  ];
  return groups.filter((group) => group.length > 0);
}
