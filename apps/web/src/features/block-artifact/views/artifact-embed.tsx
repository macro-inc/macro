import { ArtifactSurface } from '../components/artifact-surface';
import type { ArtifactEmbedProps } from './shared/artifact-embed-parts';

/** The page live in the document, taking input where it sits. */
export function ArtifactEmbed(props: ArtifactEmbedProps) {
  return (
    <div class="relative size-full">
      <ArtifactSurface
        documentId={props.documentId}
        scene={props.scene}
        props={props.props}
        host="embed"
        interactive
        onContentHeight={props.onContentHeight}
      />
    </div>
  );
}
