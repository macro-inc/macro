import { captureQueryAuthorization } from '@app/lib/urql-solid/authorization';
import { queryClient } from '@queries/client';
import { storageServiceClient } from '@service-storage/client';
import type { SharePermissionV2 } from '@service-storage/generated/schemas/sharePermissionV2';
import type { UpdateSharePermissionRequestV2 } from '@service-storage/generated/schemas/updateSharePermissionRequestV2';
import type { Pipeline } from '../core/pipeline';
import { crmKeys } from './keys';
import { patchPipelineList } from './pipelines';

/** Adapt pipeline grants to the standard sharing dialog. */
export async function fetchPipelineSharePermissions(id: string) {
  const pipeline = await storageServiceClient.getCrmPipeline(id);
  if (pipeline.isErr()) return pipeline;
  // Editors share the pipeline, so only they read its recipients.
  if (pipeline.value.grant === 'edit' || pipeline.value.grant === 'owner')
    return storageServiceClient.getCrmPipelinePermissions(id);
  return pipeline.map(
    (value): SharePermissionV2 => ({
      id,
      owner: value.userId,
      channelSharePermissions: [],
      linkShare: null,
      linkShareAccessLevel: null,
      teamShareAccessLevel: value.sharing === 'team' ? 'edit' : null,
    })
  );
}

/** Grant, change or remove channel and direct-message access. */
export function updatePipelineSharePermissions(
  id: string,
  request: Pick<UpdateSharePermissionRequestV2, 'channelSharePermissions'>
) {
  return storageServiceClient.updateCrmPipelinePermissions(id, request);
}

export async function updatePipelineTeamShare(id: string, shared: boolean) {
  const canCache = captureQueryAuthorization();
  const sharing = shared ? 'team' : 'private';
  const result = await storageServiceClient.shareCrmPipeline(id, sharing);
  if (result.isOk()) {
    if (canCache()) {
      for (const [queryKey] of queryClient.getQueriesData<Pipeline[]>({
        queryKey: crmKeys.pipelines._def,
      }))
        patchPipelineList(queryClient, queryKey, (before) =>
          before?.map((pipeline) =>
            pipeline.id === id ? { ...pipeline, sharing } : pipeline
          )
        );
    }
    await queryClient.invalidateQueries({ queryKey: crmKeys.pipelines._def });
  }
  return result;
}
