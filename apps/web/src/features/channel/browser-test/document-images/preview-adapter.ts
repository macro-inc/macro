// Stands in for `@queries/preview` in the image-document fixtures: every
// document resolves to the file type its id ends with (`logo.png`,
// `notes.pdf`), at once as a cached preview does, or with `?holdPreviews`
// only after `window.releasePreviews()`. The rest of the module is the real
// one, which other imports of the page use.
import { type Accessor, createSignal } from 'solid-js';

export * from '../../../../lib/queries/preview/index';

type FixturePreview =
  | { id: string; type: 'document'; loading: true }
  | {
      id: string;
      type: 'document';
      name: string;
      access: 'access';
      loading: false;
      fileType: string;
    };

declare global {
  interface Window {
    releasePreviews?: () => void;
  }
}

const [previewsReady, setPreviewsReady] = createSignal(
  !new URLSearchParams(location.search).has('holdPreviews')
);
window.releasePreviews = () => setPreviewsReady(true);

export function useItemPreview(
  item: Accessor<{ id: string }>
): [Accessor<FixturePreview>] {
  return [
    () =>
      previewsReady()
        ? {
            id: item().id,
            type: 'document',
            name: item().id,
            access: 'access',
            loading: false,
            fileType: item().id.split('.').pop() ?? '',
          }
        : { id: item().id, type: 'document', loading: true },
  ];
}
