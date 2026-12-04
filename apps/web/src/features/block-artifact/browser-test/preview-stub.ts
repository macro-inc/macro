/**
 * Stands in for `queries/preview.ts`: each card's picture is a page drawn
 * here, a bar and a few rows in the artifact's own hue, so the grid looks as
 * it does with stored previews.
 */

import { useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';

function hueOf(documentId: string): number {
  let hash = 0;
  for (const char of documentId) hash = (hash * 31 + char.charCodeAt(0)) % 360;
  return hash;
}

async function draw(documentId: string): Promise<Blob | null> {
  const canvas = document.createElement('canvas');
  canvas.width = 640;
  canvas.height = 400;
  const context = canvas.getContext('2d');
  if (!context) return null;
  const hue = hueOf(documentId);
  context.fillStyle = '#ffffff';
  context.fillRect(0, 0, 640, 400);
  context.fillStyle = `hsl(${hue} 60% 45%)`;
  context.fillRect(24, 24, 260, 28);
  for (let row = 0; row < 6; row++) {
    context.fillStyle = `hsl(${hue} 40% ${88 - row * 4}%)`;
    context.fillRect(24, 76 + row * 48, 120 + ((row * 97) % 440), 32);
  }
  return await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
}

export function useArtifactPreview(
  documentId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => ({
    queryKey: ['artifact-preview-fixture', documentId()],
    queryFn: () => draw(documentId()),
    enabled: enabled(),
    staleTime: Number.POSITIVE_INFINITY,
  }));
}
