// Mentions in the panes name the fixture's items without a backend.
import type { Accessor } from 'solid-js';
import type {
  ItemEntity,
  PreviewItem,
} from '../../../../lib/queries/preview/types';

export * from '../../../../lib/queries/preview/preview';

const NAMES: Record<string, string> = {
  'ops-142': 'Find why the AWS bill jumped 18%',
};

export function useItemPreview(item: Accessor<ItemEntity>) {
  const preview = (): PreviewItem => {
    const name = NAMES[item().id];
    if (!name)
      return {
        access: 'does_not_exist',
        loading: false,
        id: item().id,
        type: item().type ?? 'document',
      };
    return {
      access: 'access',
      loading: false,
      id: item().id,
      type: 'document',
      name,
      rawName: name,
    };
  };
  return [preview, { documentProperties: () => undefined }] as const;
}
