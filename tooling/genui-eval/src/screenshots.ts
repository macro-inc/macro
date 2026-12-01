/**
 * Screenshots a round's views through the web's transcript fixture
 * (`apps/web/src/features/dynamic-ui/browser-test`, `views.browser.e2e.ts`):
 * every session view, and a chat view where its widgets differ from the
 * session's for the same case and model. Entity-backed widgets become notes
 * and item mentions their names: the fixture has no backend to load them.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from './interface';
import type { RunRecord } from './run';
import { viewsFixture } from './report';

/** The fixture's test names are "draw inside the transcript on <device>, <theme>". */
export const DEFAULT_COMBOS = ['desktop, light', 'phone, dark'];

function widgetSet(view: unknown): string {
  const types = new Set<string>();
  const visit = (widgets: unknown) => {
    if (!Array.isArray(widgets)) return;
    for (const widget of widgets as { type?: string; children?: unknown }[]) {
      if (widget?.type) types.add(widget.type);
      visit(widget?.children);
    }
  };
  visit((view as { widgets?: unknown })?.widgets);
  return [...types].sort().join('+');
}

/**
 * Widgets that load their items from the workspace by id. The fixture has no
 * backend or query client, so each becomes a note saying what it held.
 */
const ENTITY_WIDGETS = ['events', 'list', 'cards', 'tags', 'channelMessage', 'agentUpdates', 'botCredential'];

function withoutEntityWidgets(widgets: unknown): unknown {
  if (!Array.isArray(widgets)) return widgets;
  return widgets.map((widget: Record<string, unknown>) => {
    if (widget?.type === 'container') return { ...widget, children: withoutEntityWidgets(widget.children) };
    // A timeline event linked to an item loads that item's preview.
    if (widget?.type === 'timeline' && Array.isArray(widget.events)) {
      return { ...widget, events: widget.events.map(({ entity: _entity, ...event }: Record<string, unknown>) => event) };
    }
    if (!ENTITY_WIDGETS.includes(String(widget?.type))) return widget;
    const items = [widget.events, widget.items, widget.tags, (widget.source as { entities?: unknown })?.entities].find(Array.isArray);
    const count = Array.isArray(items) ? `, ${items.length} item${items.length === 1 ? '' : 's'}` : '';
    const title = typeof widget.title === 'string' ? ` "${widget.title}"` : '';
    return { type: 'md', markdown: `> *${widget.type} widget${title}${count}: loads workspace items, not drawn in the eval*` };
  });
}

/** Item mentions in markdown load a preview too; the fixture shows their name. */
function withoutItemMentions(value: unknown): unknown {
  if (typeof value === 'string') {
    return value.replace(/<m-document-mention>(.*?)<\/m-document-mention>/g, (_match, json: string) => {
      try {
        const mention = JSON.parse(json) as { documentName?: string; documentId?: string };
        return `**${mention.documentName || mention.documentId}**`;
      } catch {
        return '**(item)**';
      }
    });
  }
  if (Array.isArray(value)) return value.map(withoutItemMentions);
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([key, inner]) => [key, withoutItemMentions(inner)]));
  }
  return value;
}

export function screenshotEntries(records: RunRecord[]) {
  const entries = viewsFixture(records).map((entry) => ({
    ...entry,
    view: withoutItemMentions({
      ...(entry.view as object),
      widgets: withoutEntityWidgets((entry.view as { widgets?: unknown }).widgets),
    }),
  }));
  const session = new Map(
    entries.filter((entry) => entry.surface === 'session').map((entry) => [`${entry.prompt}|${entry.model}`, entry]),
  );
  return entries.filter((entry) => {
    if (entry.surface === 'session') return true;
    const twin = session.get(`${entry.prompt}|${entry.model}`);
    return !twin || widgetSet(twin.view) !== widgetSet(entry.view);
  });
}

/** A Chromium for Playwright: the environment's, else Nix's. */
function chromium(): string {
  const configured = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
  if (configured) return configured;
  const built = Bun.spawnSync(['nix', 'build', '--no-link', '--print-out-paths', 'nixpkgs#chromium']);
  if (built.exitCode !== 0) throw new Error('no Chromium: set PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH');
  return join(built.stdout.toString().trim(), 'bin', 'chromium');
}

export function renderScreenshots(records: RunRecord[], resultsDir: string, outDir: string, combos = DEFAULT_COMBOS) {
  const entries = screenshotEntries(records);
  const viewsFile = join(resultsDir, 'screenshot-views.json');
  writeFileSync(viewsFile, `${JSON.stringify(entries, null, 1)}\n`);
  mkdirSync(outDir, { recursive: true });
  const web = join(REPO_ROOT, 'apps', 'web');
  const result = Bun.spawnSync(
    [
      'tests/view-parity/isolated-network.sh',
      '',
      'bunx',
      'playwright',
      'test',
      '--config',
      'src/features/dynamic-ui/browser-test/playwright.config.ts',
      'views.browser.e2e.ts',
      '--project',
      'desktop',
      '-g',
      combos.join('|'),
    ],
    {
      cwd: web,
      stdout: 'inherit',
      stderr: 'inherit',
      env: {
        ...process.env,
        GENUI_VIEWS_FILE: viewsFile,
        GENUI_SCREENSHOT_DIR: outDir,
        PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH: chromium(),
        // Vite and its tools size thread pools to every CPU otherwise.
        RAYON_NUM_THREADS: process.env.RAYON_NUM_THREADS ?? '8',
        UV_THREADPOOL_SIZE: process.env.UV_THREADPOOL_SIZE ?? '8',
      },
    },
  );
  if (result.exitCode !== 0) throw new Error(`the screenshot run failed (exit ${result.exitCode})`);
  return entries.length;
}
