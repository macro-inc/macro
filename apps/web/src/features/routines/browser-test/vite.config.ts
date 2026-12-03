import { fileURLToPath } from 'node:url';
import { defineConfig, type Plugin, type UserConfig } from 'vite';
import { createAppViteConfig } from '../../../../vite.base';

const directory = fileURLToPath(new URL('.', import.meta.url));
const KNOB_ENTITY = fileURLToPath(
  new URL('../components/routine-knob-entity.tsx', import.meta.url)
);
const TRIGGER_MENU = fileURLToPath(
  new URL('../components/routine-trigger-menu.tsx', import.meta.url)
);

/**
 * What an entity knob's value reads to name its item, answered from the
 * fixture's items instead of the app's previews and quick access.
 */
const ENTITY_STAND_INS: Record<string, string> = {
  '@property/hooks': `${directory}stubs/entity-display.tsx`,
  '@core/context/quickAccess': `${directory}stubs/quick-access.ts`,
  '@core/component/UserIcon': `${directory}stubs/user-icon.tsx`,
};

const QUERIES = fileURLToPath(new URL('../queries/', import.meta.url));
const TEMPLATE_UPDATE_OFFER = fileURLToPath(
  new URL('../template-update-offer.ts', import.meta.url)
);
const TEMPLATE_UPDATE_QUERIES = `${QUERIES}template-update.ts`;

/**
 * What a routine's template update reads and writes, answered in memory:
 * the scheduler's routes, a query cache without the app's persistence, and
 * the routine sharing flag.
 */
function templateUpdateStandIn(source: string, importer: string) {
  if (!importer.startsWith(QUERIES) && importer !== TEMPLATE_UPDATE_OFFER)
    return null;
  if (source === '@queries/client') return `${directory}stubs/query-client.ts`;
  if (importer === TEMPLATE_UPDATE_QUERIES) {
    if (source === '@service-scheduled-action/client')
      return `${directory}stubs/template-update-client.ts`;
    if (source === '@core/constant/featureFlags')
      return `${directory}stubs/routine-sharing-flag.ts`;
  }
  if (
    importer === TEMPLATE_UPDATE_OFFER &&
    source === '@app/lib/analytics/posthog'
  )
    return `${directory}stubs/routine-sharing-flag.ts`;
  return null;
}

function entityStandIns(): Plugin {
  return {
    name: 'routine-knob-entity-stand-ins',
    enforce: 'pre',
    resolveId(source, importer) {
      const standIn = importer && templateUpdateStandIn(source, importer);
      if (standIn) return standIn;
      // The trigger menu's default time zone, without the viewer's settings.
      if (
        importer === TRIGGER_MENU &&
        source === '@app/features/calendar-time-zone/calendar-time-zone'
      )
        return `${directory}stubs/calendar-time-zone.ts`;
      if (importer !== KNOB_ENTITY) return null;
      return ENTITY_STAND_INS[source] ?? null;
    },
  };
}

// Keep browser fixture optimization independent of a running native preview.
export default defineConfig(async (environment) => {
  const base: UserConfig = await createAppViteConfig()(environment);
  return {
    ...base,
    plugins: [entityStandIns(), ...(base.plugins ?? [])],
    cacheDir: 'node_modules/.vite-routine-code-tests',
  };
});
