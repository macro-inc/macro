/** File-type mutations used by document entities. */
import { setFileType } from '@core/component/FileList/itemOperations';
import { toast } from '@core/component/Toast/Toast';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { setHistoryItemFileType } from '@queries/history/history';
import { setPreviewFileType } from '@queries/preview';
import { ownTouchStamp } from '@queries/soup/normalized-cache/own-touch';
import type { FileType } from '@service-storage/generated/schemas/fileType';
import { useMutation } from '@tanstack/solid-query';

type FileTypeUpdateVariables = {
  id: string;
  fileType: FileType;
  oldFileType: string | undefined;
};

function performOptimisticFileTypeUpdate(id: string, fileType: string) {
  setPreviewFileType(id, fileType);
  setHistoryItemFileType(id, fileType);
  // A file-type change is an Edited activity, i.e. a touch (own-touch.ts).
  ownTouchStamp(id);
}

function rollbackFileTypeUpdate(oldFileType: string | undefined, id: string) {
  if (oldFileType) {
    setPreviewFileType(id, oldFileType);
    setHistoryItemFileType(id, oldFileType);
  }
}

export function createUpdateFileTypeMutation() {
  return useMutation<
    boolean,
    Error,
    FileTypeUpdateVariables,
    { generation: string }
  >(() => ({
    mutationFn: async ({ id, fileType }) => {
      const success = await setFileType({ id, fileType });
      if (!success) {
        throw new Error('Failed to update file type');
      }
      return true;
    },
    onMutate: ({ id, fileType }) => {
      const generation = cacheSessionGeneration.capture();
      performOptimisticFileTypeUpdate(id, fileType);
      return { generation };
    },
    onError: (_error, { id, oldFileType }, context) => {
      toast.failure('Failed to update file type');
      if (context) {
        if (cacheSessionGeneration.isCurrent(context.generation))
          rollbackFileTypeUpdate(oldFileType, id);
        return false;
      }
      return true;
    },
  }));
}
