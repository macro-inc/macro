import type { EmbedProps } from '../../core/embed-settings';

/** An artifact page embedded in a document, as both platforms get it. */
export type ArtifactEmbedProps = {
  documentId: string;
  /** The name a reader hears for the embed. */
  name: string;
  scene: string | undefined;
  props: EmbedProps;
  onContentHeight: (height: number) => void;
};
