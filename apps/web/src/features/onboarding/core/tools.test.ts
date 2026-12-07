import { describe, expect, it } from 'vitest';
import nativeApps from '../../../../../../crates/integrations/connectors/outbound/src/app_directory/native_apps.json?raw';
import { ONBOARDING_FEATURED_TOOLS } from './tools';

type ShippedApp = { name: string; icon_url?: string | null };
const shipped = new Map(
  Object.entries(JSON.parse(nativeApps) as Record<string, ShippedApp>)
);

describe('onboarding featured tools', () => {
  it('features only apps the native catalog serves, under its names and icons', () => {
    for (const tool of ONBOARDING_FEATURED_TOOLS) {
      // GitHub is the account link, the one native app outside the overlays.
      const app =
        tool.slug === 'github'
          ? { name: 'GitHub', icon_url: null }
          : shipped.get(tool.slug);
      expect(app, tool.slug).toBeDefined();
      expect({ name: tool.name, iconUrl: tool.iconUrl }, tool.slug).toEqual({
        name: app?.name,
        iconUrl: app?.icon_url ?? null,
      });
    }
  });
});
