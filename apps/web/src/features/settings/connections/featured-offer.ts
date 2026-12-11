import {
  type CatalogApp,
  type ConnectorSource,
  useConnectorCatalogAppsQuery,
} from '@queries/connectors';
import type { Accessor } from 'solid-js';
import { catalogNotices, catalogStatusLabel, type RowNotice } from './notices';

/**
 * What the catalog says about connecting a featured app (GitHub, Slack,
 * Linear, Notion, Granola) the user does not hold: whether Connect is
 * offered, the status word when it isn't, its notices and its provider.
 */
export type FeaturedOffer = {
  connectable: boolean;
  /** The status word of an app that can't be connected. */
  statusLabel?: string;
  notices: RowNotice[];
  /** Who connecting it would go through; `undefined` when unknown. */
  source?: ConnectorSource;
};

const UNKNOWN: FeaturedOffer = { connectable: true, notices: [] };

/**
 * The offer for a featured app from the catalog's entry for it, the way a
 * catalog row shows that entry. Until the catalog has loaded (or when it
 * failed to), nothing is known and Connect stays offered. The catalog lists
 * every app, so one it has no entry for has no way to connect.
 */
export function featuredOffer(catalog: {
  loaded: boolean;
  entry: CatalogApp | undefined;
}): FeaturedOffer {
  if (!catalog.loaded) return UNKNOWN;
  const entry = catalog.entry;
  if (!entry) {
    const missing = { availability: 'unavailable' } as const;
    return {
      connectable: false,
      statusLabel: catalogStatusLabel(missing),
      notices: catalogNotices(missing),
    };
  }
  const statusLabel = catalogStatusLabel(entry);
  return {
    connectable: statusLabel === undefined,
    statusLabel,
    notices: catalogNotices(entry),
    source: entry.source,
  };
}

/** The catalog's offer for featured app `slug`, as it loads. */
export function useFeaturedOffer(slug: string): Accessor<FeaturedOffer> {
  const catalogApps = useConnectorCatalogAppsQuery();
  return () =>
    featuredOffer({
      loaded: catalogApps.isSuccess,
      entry: catalogApps.isSuccess ? catalogApps.data.get(slug) : undefined,
    });
}
