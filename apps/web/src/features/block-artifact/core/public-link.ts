/**
 * An artifact's public page under the web app's base (ending in `/`):
 * `/app/artifact/<id>/public`. Shared links open on the web, so callers pass
 * the web app's base even from the desktop app.
 */
export function publicPageLink(base: string, documentId: string): string {
  return `${base}artifact/${encodeURIComponent(documentId)}/public`;
}

/** The same page as its owner's View as visitor shows it. */
export function visitorPreviewLink(base: string, documentId: string): string {
  return `${publicPageLink(base, documentId)}?preview=true`;
}
