import type { DocumentPropValue, GraphicsCommand } from '@macro-inc/graphics';

export const canEmbedDocument = (fileType: string) =>
  fileType === 'md' || fileType === 'canvas' || fileType === 'artifact';

/** Presentation is durable; focus and input ownership stay local to the host. */
export const setDocumentDisplayCommand: GraphicsCommand<{
  id: string;
  display: 'preview' | 'embed';
}> = {
  id: 'set-document-display',
  apply: ({ document }, { id, display }) => {
    const item = document.items[id];
    if (
      item?.type !== 'document' ||
      (display === 'embed' && !canEmbedDocument(item.geometry.fileType)) ||
      (item.geometry.display ?? 'preview') === display
    )
      return { document };
    return {
      document: {
        ...document,
        items: {
          ...document.items,
          [id]: {
            ...item,
            geometry: { ...item.geometry, display },
          },
        },
      },
    };
  },
};

/**
 * What an artifact on the canvas opens: its scene, kept in `subpath`, and the
 * props it passes to the page. `undefined` clears either.
 */
export const setArtifactEmbedCommand: GraphicsCommand<{
  id: string;
  scene: string | undefined;
  props: Readonly<Record<string, DocumentPropValue>>;
}> = {
  id: 'set-artifact-embed',
  apply: ({ document }, { id, scene, props }) => {
    const item = document.items[id];
    if (item?.type !== 'document' || item.geometry.fileType !== 'artifact') {
      return { document };
    }

    const { subpath: _subpath, props: _props, ...geometry } = item.geometry;
    return {
      document: {
        ...document,
        items: {
          ...document.items,
          [id]: {
            ...item,
            geometry: {
              ...geometry,
              ...(scene ? { subpath: scene } : {}),
              ...(Object.keys(props).length > 0 ? { props } : {}),
            },
          },
        },
      },
    };
  },
};
