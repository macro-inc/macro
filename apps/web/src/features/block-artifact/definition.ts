import { defineBlock, LoadErrors, loadResult } from '@core/block';
import { lazy } from '@core/util/lazy';
import { err, ok } from 'neverthrow';
import { ArtifactLoading } from './components/artifact-notice';
import { fetchArtifactDocument } from './queries/document';

export const ARTIFACT_MIME = 'application/x-macro-artifact';

/**
 * An artifact: an HTML page an agent published as a Macro document. The block
 * loads the document's metadata and access; the page itself loads in Macro's
 * frame from the artifact's own origin. Off behind `enable-artifacts`, which
 * the component reads once flags have loaded.
 */
export const definition = defineBlock({
  name: 'artifact',
  description: 'agent-written HTML pages, shown in Macro’s frame',
  accepted: { artifact: ARTIFACT_MIME },
  loading: ArtifactLoading,
  component: lazy(() => import('./artifact-block')),
  liveTrackingEnabled: false,
  async load(source, intent) {
    if (source.type !== 'dss') return LoadErrors.INVALID;
    const maybeDocument = await loadResult(fetchArtifactDocument(source.id));
    if (intent === 'preload') return ok({ type: 'preload', origin: source });
    if (maybeDocument.isErr()) return err(maybeDocument.error);
    const { documentMetadata, userAccessLevel } = maybeDocument.value;
    return ok({ documentMetadata, userAccessLevel });
  },
});
