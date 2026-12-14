import { fileURLToPath } from 'node:url';
import { defineConfig, mergeConfig } from 'vite';
import { createAppViteConfig } from '../../../vite.base.ts';
import { fakeFlagPig } from '../../flagpig-fake';

const directory = fileURLToPath(new URL('.', import.meta.url));
const appConfig = createAppViteConfig();

// The app's config, with the dependency scan starting from this fixture so a
// cold dev server bundles every dependency before the first load.
export default defineConfig(async (env) =>
  mergeConfig(await appConfig(env), {
    plugins: [fakeFlagPig()],
    cacheDir: `${directory}.vite`,
    optimizeDeps: {
      entries: [
        'tests/ui/database/company-select.html',
        'tests/ui/database/contact-mentions.html',
        'tests/ui/database/database-row-mentions.html',
        'tests/ui/database/embed.html',
        'tests/ui/database/filter-panel.html',
        'tests/ui/database/column-filter.html',
        'tests/ui/database/grid.html',
        'tests/ui/database/import-plan-row.html',
        'tests/ui/database/list-rows.html',
        'tests/ui/database/record-search.html',
        'tests/ui/database/row-entity-chips.html',
        'tests/ui/database/timeline.html',
        'tests/ui/database/toolbar.html',
      ],
    },
  })
);
