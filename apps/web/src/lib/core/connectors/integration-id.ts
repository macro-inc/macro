/**
 * Old product ids and the integration each belongs to. Macro connects,
 * pins and checks integrations only (`google`, `microsoft`), but data
 * stored before that may still name a product: import job sources, connect
 * chips in old messages, old agent pins, routine drafts in local storage.
 * Kept while stored data may carry product ids; the one list of them.
 */
const PRODUCT_INTEGRATIONS: ReadonlyMap<string, string> = new Map([
  ['google_docs', 'google'],
  ['google_drive', 'google'],
  ['google_sheets', 'google'],
  ['microsoft_bookings', 'microsoft'],
  ['microsoft_entra-id', 'microsoft'],
  ['microsoft_excel', 'microsoft'],
  ['microsoft_onedrive', 'microsoft'],
  ['microsoft_onenote', 'microsoft'],
  ['microsoft_sharepoint', 'microsoft'],
]);

/** The integration id for a slug: an old product id as its integration. */
export function integrationId(slug: string): string {
  return PRODUCT_INTEGRATIONS.get(slug) ?? slug;
}

/** A connector key (`app/{slug}`) with an old product id as its integration. */
export function integrationKey(key: string): string {
  if (!key.startsWith('app/')) return key;
  return `app/${integrationId(key.slice('app/'.length))}`;
}

/**
 * Pinned or required apps by integration id: an old product pin
 * (`google_drive`) becomes its integration (`google`), each listed once.
 */
export function appsByIntegration<T extends { app_slug: string }>(
  apps: readonly T[]
): T[] {
  const seen = new Set<string>();
  return apps.flatMap((app) => {
    const id = integrationId(app.app_slug);
    if (seen.has(id)) return [];
    seen.add(id);
    return [{ ...app, app_slug: id }];
  });
}
