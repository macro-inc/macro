import { EmbeddedBlock } from '@components/app/embedded-block';
import { useContext } from 'solid-js';
import type { CanvasEmbedViewProps } from './components/embed-view';
import { CanvasAncestry } from './context/canvas-ancestry';
import { CanvasArtifactEmbed } from './views/artifact-document-embed';

/** The existing app's block loader/sync boundary; graphics only stores a reference. */
export function CanvasBlockEmbed(props: CanvasEmbedViewProps) {
  // An artifact is a page in Macro's frame, not a block to mount.
  if (props.geometry.fileType === 'artifact') {
    return <CanvasArtifactEmbed {...props} />;
  }
  const ancestors = useContext(CanvasAncestry);
  if (ancestors.includes(props.geometry.documentId) || ancestors.length >= 8)
    return (
      <div class="p-4 text-sm text-ink-muted">
        Open this canvas separately to view it.
      </div>
    );
  return (
    <EmbeddedBlock
      kind={props.geometry.fileType === 'canvas' ? 'canvas' : 'md'}
      documentId={props.geometry.documentId}
      name={props.geometry.name}
      active={props.active}
      onExit={props.onExit}
      scopeName="canvas-embed"
    />
  );
}
