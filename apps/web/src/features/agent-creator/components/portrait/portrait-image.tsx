// From the agents view's New agent dialog (#12978, by Jacob).
import { ResultAsync } from 'neverthrow';
import { render } from 'solid-js/web';
import type { AgentPortrait } from '../../core/agent-portrait';
import { GeneratedPortrait } from './generated-portrait';

/** Large enough for the biggest avatar the app draws, at 2x. */
const PORTRAIT_IMAGE_SIZE = 256;
const SVG_NAMESPACE = 'http://www.w3.org/2000/svg';

export type PortraitImageError = { kind: 'render-failed' };

async function drawPortrait(portrait: AgentPortrait): Promise<File> {
  // The same component the sidebar draws, rendered off screen.
  const host = document.createElement('div');
  const dispose = render(() => <GeneratedPortrait portrait={portrait} />, host);

  try {
    const svg = host.querySelector('svg');
    if (!svg) throw new Error('portrait did not render');
    svg.setAttribute('xmlns', SVG_NAMESPACE);
    svg.setAttribute('width', String(PORTRAIT_IMAGE_SIZE));
    svg.setAttribute('height', String(PORTRAIT_IMAGE_SIZE));
    const markup = new XMLSerializer().serializeToString(svg);

    const image = new Image();
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(markup)}`;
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
  } finally {
    dispose();
  }
}

/**
 * A generated portrait as a PNG file, to upload as an agent's own picture so
 * every surface that draws the agent shows the same face.
 */
export function portraitImageFile(
  portrait: AgentPortrait
): ResultAsync<File, PortraitImageError> {
  return ResultAsync.fromPromise(
    drawPortrait(portrait),
    (): PortraitImageError => ({ kind: 'render-failed' })
  );
}
