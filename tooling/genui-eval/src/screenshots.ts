/**
 * Screenshots a round's views through the web's transcript fixture
 * (`apps/web/src/features/dynamic-ui/browser-test`, `views.browser.e2e.ts`):
 * every session view, and a chat view where its widgets differ from the
 * session's for the same case and model. Each entry names the case's
 * workspace items, which the fixture's fake previews show.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from './interface';
import { scenarios } from '../scenarios';
import type { RunRecord } from './run';
import type { Scenario } from './types';
import { viewsFixture } from './report';

/** The fixture's test names are "draw inside the transcript on <device>, <theme>". */
export const DEFAULT_COMBOS = ['desktop, light', 'phone, dark'];
export const ALL_COMBOS = ['desktop, light', 'desktop, dark', 'phone, light', 'phone, dark'];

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

/** Id fields in the case data, and the item type each names. */
const ID_FIELDS: Record<string, string | undefined> = {
  eventId: 'calendar_event',
  threadId: 'email_thread',
  taskId: 'task',
  documentId: 'document',
  id: undefined,
};
const NAME_FIELDS = ['title', 'subject', 'name'];

/**
 * The workspace items a case's data holds, by id, so the fixture names the
 * cards, lists and mentions a view points at: each record with an id and a
 * title, and each handle an earlier read opened (`byId("doc_x")`).
 */
export function caseItems(scenario: Scenario): Record<string, { name: string; type?: string }> {
  const items: Record<string, { name: string; type?: string }> = {};
  const visit = (value: unknown) => {
    if (Array.isArray(value)) return value.forEach(visit);
    if (!value || typeof value !== 'object') return;
    const record = value as Record<string, unknown>;
    const name = NAME_FIELDS.map((field) => record[field]).find((field) => typeof field === 'string');
    for (const [field, type] of Object.entries(ID_FIELDS)) {
      const id = record[field];
      if (typeof id === 'string' && typeof name === 'string') items[id] = type ? { name, type } : { name };
    }
    Object.values(record).forEach(visit);
  };
  for (const read of scenario.reads) {
    visit(read.value);
    for (const [, id] of read.call.matchAll(/byId\("([^"]+)"\)/g)) items[id] ??= { name: id };
  }
  return items;
}

export function screenshotEntries(records: RunRecord[]) {
  const entries = viewsFixture(records).map((entry) => {
    const scenario = scenarios.find((candidate) => candidate.id === entry.caseId);
    return { ...entry, items: scenario ? caseItems(scenario) : {} };
  });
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

/** `only` limits the run to views by id (`<case>--<model>--<surface>`). */
export function renderScreenshots(
  records: RunRecord[],
  resultsDir: string,
  outDir: string,
  combos = DEFAULT_COMBOS,
  only?: string[],
) {
  const entries = screenshotEntries(records).filter((entry) => !only || only.includes(entry.id));
  if (only && entries.length !== only.length) {
    const missing = only.filter((id) => !entries.some((entry) => entry.id === id));
    throw new Error(`no view to screenshot for ${missing.join(', ')}`);
  }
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
