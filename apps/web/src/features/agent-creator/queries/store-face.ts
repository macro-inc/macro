import { staticFileIdEndpoint } from '@core/constant/servers';
import { uploadFile } from '@core/util/upload';
import type { Span } from '@macro-inc/observability';
import { portraitImageFile } from '../components/portrait/portrait-image';
import { portraitOf } from '../core/agent-portrait';
import type { AgentFace } from '../core/character';

/**
 * The agent's picture as the server keeps it: an uploaded one as it is; a
 * generated portrait drawn to an image and stored, as the agents view's New
 * agent dialog does (#12978), so mentions and messages show the same face.
 */
export async function storeFace(face: AgentFace, span: Span): Promise<string> {
  if (face.kind === 'picture') return face.url;
  const file = await portraitImageFile(portraitOf(face.look));
  if (file.isErr()) {
    span.setAttr('agent.face_failed', 'render');
    throw new Error('portrait did not render');
  }
  const stored = await uploadFile(file.value, 'static');
  if (stored.failed || stored.destination !== 'static') {
    span.setAttr('agent.face_failed', 'upload');
    throw stored.failed ? stored.error : new Error('portrait not stored');
  }
  return staticFileIdEndpoint(stored.id);
}
