// From the agents view's New agent dialog (#12978, by Jacob).
import {
  type AgentLook,
  PORTRAIT_IMAGE_SIZE,
  portraitSvg,
} from '@macro-inc/agent-portrait';
import { ResultAsync } from 'neverthrow';

export type PortraitImageError = { kind: 'render-failed' };

async function drawPortrait(look: AgentLook): Promise<File> {
  // The same markup the sidebar draws, and an agent draws its own face from.
  const image = new Image();
  image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(portraitSvg(look))}`;
  await image.decode();

  const canvas = document.createElement('canvas');
  canvas.width = PORTRAIT_IMAGE_SIZE;
  canvas.height = PORTRAIT_IMAGE_SIZE;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('no 2d canvas');
  context.drawImage(image, 0, 0, PORTRAIT_IMAGE_SIZE, PORTRAIT_IMAGE_SIZE);

  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, 'image/png')
  );
  if (!blob) throw new Error('portrait did not encode');
  return new File([blob], 'agent-portrait.png', { type: 'image/png' });
}

/**
 * A generated portrait as a PNG file, to upload as an agent's own picture so
 * every surface that draws the agent shows the same face.
 */
export function portraitImageFile(
  look: AgentLook
): ResultAsync<File, PortraitImageError> {
  return ResultAsync.fromPromise(
    drawPortrait(look),
    (): PortraitImageError => ({ kind: 'render-failed' })
  );
}
