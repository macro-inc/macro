import type { CatalogApp } from '@service-cognition/generated/schemas';

/**
 * Whether a catalog app can be connected now, as the server computed it. One
 * that can't is listed greyed, without a way to connect it; its notices say
 * why.
 */
export function catalogAppConnectable(
  app: Pick<CatalogApp, 'availability'>
): boolean {
  return app.availability === 'available';
}

/**
 * Whether the app a catalog lookup is for can be connected now. Until the
 * catalog has loaded (or when it failed to), nothing is known and connecting
 * stays offered. The catalog lists every app, so an app it has no entry for
 * has no way to connect.
 */
export function catalogLookupConnectable(catalog: {
  loaded: boolean;
  entry: Pick<CatalogApp, 'availability'> | undefined;
}): boolean {
  if (!catalog.loaded) return true;
  if (!catalog.entry) return false;
  return catalogAppConnectable(catalog.entry);
}
