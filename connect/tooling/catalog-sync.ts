// Check that a deployed public catalog matches the registry at this commit.
// bun connect/tooling/catalog-sync.ts <base-url> [--stack dev|prod]
//   [--registry crates/connect_registry/apps] [--retries 5]

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

export type CatalogApp = { id: string; name: string; status: string };
export type HtmlRow = { id: string; section: 'live' | 'pending' | null };
export type HtmlSections = {
  rows: HtmlRow[];
  idAttributeCount: number;
  liveCount: number | null;
  pendingCount: number | null;
  duplicateHeadings: string[];
};

// The repository root: Connect's tooling lives in connect/tooling.
const repoRoot = join(import.meta.dir, '..', '..');

/** The top-level string fields catalog checks read (`id`, `name`, `status`,
 * `superseded_by`), from the lines before the first `[table]`. Not a TOML
 * parser: Bun's rejects the registry's local dates (`probed = 2026-10-31`),
 * and these four are always one-line basic strings. */
function topLevelFields(
  toml: string,
  app: string,
): Record<string, string | undefined> {
  const top = toml.split(/^\[/m)[0] ?? '';
  const field = (key: string) =>
    top.match(new RegExp(`^${key}\\s*=\\s*"([^"\\\\]*)"\\s*(?:#.*)?$`, 'm'))?.[1];
  const superseded = field('superseded_by');
  // A form this doesn't read would list a superseded app; refuse it instead.
  if (superseded === undefined && /^\s*superseded_by\s*=/m.test(top))
    throw new Error(`${app}: superseded_by must be a one-line "string"`);
  return {
    id: field('id'),
    name: field('name'),
    status: field('status'),
    superseded_by: superseded,
  };
}

/** Read every listed app directory; a malformed or mismatched entry is an
 * error. An app with `superseded_by` is never listed, so it isn't read. */
export function readRegistry(
  directory = join(repoRoot, 'crates', 'connect_registry', 'apps'),
): CatalogApp[] {
  return readdirSync(directory, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .flatMap(({ name: directoryName }) => {
      const app = topLevelFields(
        readFileSync(join(directory, directoryName, 'app.toml'), 'utf8'),
        directoryName,
      );
      if (app.id !== directoryName)
        throw new Error(
          `${directoryName}: app.toml id is ${JSON.stringify(app.id)}, expected ${directoryName}`,
        );
      if (typeof app.name !== 'string' || !app.name)
        throw new Error(`${directoryName}: missing name`);
      if (app.status !== 'live' && app.status !== 'pending')
        throw new Error(
          `${directoryName}: invalid status ${JSON.stringify(app.status)}`,
        );
      if (app.superseded_by !== undefined) return [];
      return [{ id: directoryName, name: app.name, status: app.status }];
    })
    .sort((a, b) => a.id.localeCompare(b.id));
}

/** The small Pulumi YAML list used for CONNECT_PREVIEW_APPS. */
export function parsePreviewApps(yaml: string): Set<string> {
  const lines = yaml.split(/\r?\n/);
  const key = lines.findIndex((line) =>
    /^\s*macro-connect:previewApps:\s*(?:#.*)?$/.test(line),
  );
  const apps = new Set<string>();
  if (key < 0) return apps;
  const indent = lines[key].match(/^\s*/)?.[0].length ?? 0;
  for (const line of lines.slice(key + 1)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith('#')) continue;
    const depth = line.match(/^\s*/)?.[0].length ?? 0;
    if (depth <= indent) break;
    const item = trimmed.match(/^-\s+([a-z0-9_]+)\s*(?:#.*)?$/);
    if (!item) throw new Error(`invalid previewApps list item: ${trimmed}`);
    apps.add(item[1]);
  }
  return apps;
}

/** Find app rows and the section heading immediately preceding each row. */
export function parseHtmlSections(html: string): HtmlSections {
  const headings = [
    ...html.matchAll(
      /<h2\b[^>]*>\s*(Available|Not available yet)\s*\((\d+)\)\s*<\/h2>/g,
    ),
  ].map((match) => ({
    position: match.index,
    section:
      match[1] === 'Available' ? ('live' as const) : ('pending' as const),
    count: Number(match[2]),
  }));
  const rows = [
    ...html.matchAll(/<li\b[^>]*\bid\s*=\s*["']([^"']+)["'][^>]*>/g),
  ].map((match): HtmlRow => {
    const heading = headings.findLast(
      (candidate) => candidate.position < match.index,
    );
    return { id: match[1], section: heading?.section ?? null };
  });
  const bySection = (section: 'live' | 'pending') =>
    headings.filter((heading) => heading.section === section);
  return {
    rows,
    idAttributeCount: [...html.matchAll(/<li\b[^>]*\bid\s*=/g)].length,
    liveCount: bySection('live')[0]?.count ?? null,
    pendingCount: bySection('pending')[0]?.count ?? null,
    duplicateHeadings: (['live', 'pending'] as const).filter(
      (section) => bySection(section).length > 1,
    ),
  };
}

/** Every returned difference becomes one CI failure line. */
export function compareCatalog(
  registry: CatalogApp[],
  served: CatalogApp[],
  html: string,
  previews = new Set<string>(),
): string[] {
  const differences: string[] = [];
  const expected = new Map(registry.map((app) => [app.id, app]));
  const actual = new Map(served.map((app) => [app.id, app]));
  const missing = registry
    .filter((app) => !actual.has(app.id))
    .map((app) => app.id);
  const extra = served
    .filter((app) => !expected.has(app.id))
    .map((app) => app.id);
  if (missing.length) differences.push(`JSON missing: ${missing.join(', ')}`);
  if (extra.length) differences.push(`JSON extra: ${extra.join(', ')}`);
  for (const [id, count] of counts(served.map((app) => app.id)))
    if (count > 1) differences.push(`JSON duplicate id: ${id} (${count})`);
  for (const app of registry) {
    const got = actual.get(app.id);
    if (!got) continue;
    if (got.name !== app.name)
      differences.push(
        `${app.id}: JSON name ${JSON.stringify(got.name)}, expected ${JSON.stringify(app.name)}`,
      );
    const status = previews.has(app.id) ? 'live' : app.status;
    if (got.status !== status)
      differences.push(
        `${app.id}: JSON status ${JSON.stringify(got.status)}, expected ${JSON.stringify(status)}`,
      );
  }
  for (const id of previews)
    if (!expected.has(id))
      differences.push(`preview app absent from registry: ${id}`);

  const page = parseHtmlSections(html);
  if (page.idAttributeCount !== page.rows.length)
    differences.push(
      `HTML has ${page.idAttributeCount - page.rows.length} unquoted or malformed li id attributes`,
    );
  for (const section of page.duplicateHeadings)
    differences.push(`HTML duplicate ${section} heading`);
  const rowCounts = counts(page.rows.map((row) => row.id));
  for (const app of registry) {
    const count = rowCounts.get(app.id) ?? 0;
    if (count !== 1)
      differences.push(`${app.id}: HTML has ${count} rows, expected 1`);
  }
  for (const [id, count] of rowCounts)
    if (!expected.has(id)) differences.push(`HTML extra row: ${id} (${count})`);
  for (const row of page.rows) {
    const app = expected.get(row.id);
    if (!app) continue;
    const section =
      previews.has(row.id) || app.status === 'live' ? 'live' : 'pending';
    if (row.section !== section)
      differences.push(
        `${row.id}: HTML section ${row.section ?? 'none'}, expected ${section}`,
      );
  }
  const live = registry.filter(
    (app) => previews.has(app.id) || app.status === 'live',
  ).length;
  const pending = registry.length - live;
  if (page.liveCount !== live && (live !== 0 || page.liveCount !== null))
    differences.push(
      `HTML Available count ${page.liveCount ?? 'missing'}, expected ${live}`,
    );
  if (
    page.pendingCount !== pending &&
    (pending !== 0 || page.pendingCount !== null)
  )
    differences.push(
      `HTML Not available yet count ${page.pendingCount ?? 'missing'}, expected ${pending}`,
    );
  return differences;
}

function counts(ids: string[]): Map<string, number> {
  const result = new Map<string, number>();
  for (const id of ids) result.set(id, (result.get(id) ?? 0) + 1);
  return result;
}

async function get(url: string, retries: number): Promise<string> {
  let last = 'request failed';
  for (let attempt = 1; attempt <= retries; attempt++) {
    try {
      const response = await fetch(url, {
        signal: AbortSignal.timeout(15_000),
      });
      if (response.status === 200) return await response.text();
      last = `HTTP ${response.status}`;
    } catch (error) {
      last = error instanceof Error ? error.message : String(error);
    }
    if (attempt < retries) await Bun.sleep(3_000);
  }
  throw new Error(
    `${new URL(url).pathname}: ${last} after ${retries} attempts`,
  );
}

async function main() {
  const args = process.argv.slice(2);
  const base = args.shift();
  if (!base)
    throw new Error(
      'usage: bun connect/tooling/catalog-sync.ts <base-url> [--stack dev|prod] [--registry crates/connect_registry/apps] [--retries 5]',
    );
  const url = new URL(base);
  if (
    !['http:', 'https:'].includes(url.protocol) ||
    url.username ||
    url.password ||
    url.search ||
    url.hash
  )
    throw new Error(
      'base-url must be an HTTP(S) URL without credentials, query, or fragment',
    );
  let stack: 'dev' | 'prod' | undefined;
  let directory = join(repoRoot, 'crates', 'connect_registry', 'apps');
  let retries = 5;
  for (let i = 0; i < args.length; i++) {
    const option = args[i];
    const value = args[++i];
    if (option === '--stack' && (value === 'dev' || value === 'prod'))
      stack = value;
    else if (option === '--registry' && value) directory = value;
    else if (option === '--retries' && /^[1-9]\d*$/.test(value ?? ''))
      retries = Number(value);
    else throw new Error(`invalid option ${option} ${value ?? ''}`);
  }
  const registry = readRegistry(directory);
  const previews = stack
    ? parsePreviewApps(
        readFileSync(
          join(repoRoot, 'infra', 'stacks', 'macro-connect', `Pulumi.${stack}.yaml`),
          'utf8',
        ),
      )
    : new Set<string>();
  const root = url.toString().replace(/\/$/, '');
  const json = JSON.parse(
    await get(`${root}/v1/catalog?status=all`, retries),
  ) as unknown;
  if (
    !Array.isArray(json) ||
    !json.every(
      (app) =>
        app &&
        typeof app === 'object' &&
        typeof app.id === 'string' &&
        typeof app.name === 'string' &&
        typeof app.status === 'string',
    )
  )
    throw new Error(
      '/v1/catalog?status=all: expected an array of apps with id, name, status',
    );
  const html = await get(`${root}/catalog`, retries);
  const differences = compareCatalog(
    registry,
    json as CatalogApp[],
    html,
    previews,
  );
  if (differences.length) {
    for (const difference of differences)
      console.error(`FAIL catalog: ${difference}`);
    process.exitCode = 1;
  } else {
    const live = registry.filter(
      (app) => previews.has(app.id) || app.status === 'live',
    ).length;
    console.log(`PASS catalog: ${registry.length} apps, ${live} live, ${root}`);
  }
}

if (import.meta.main) {
  main().catch((error) => {
    console.error(
      `FAIL catalog: ${error instanceof Error ? error.message : String(error)}`,
    );
    process.exitCode = 1;
  });
}
