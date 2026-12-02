// Stands in for `@queries/preview` in the image-document fixture: every
// document resolves at once to the file type its id ends with
// (`logo.png`, `notes.pdf`), as a cached preview does. The rest of the module
// is the real one, which other imports of the page use.
import type { Accessor } from 'solid-js';

export * from '../../../../lib/queries/preview/index';

type FixturePreview = {
  id: string;
  type: 'document';
  name: string;
  access: 'access';
  loading: false;
  fileType: string;
};

export function useItemPreview(
  item: Accessor<{ id: string }>
): [Accessor<FixturePreview>] {
  return [
    () => ({
      id: item().id,
      type: 'document',
      name: item().id,
      access: 'access',
      loading: false,
      fileType: item().id.split('.').pop() ?? '',
    }),
  ];
}
