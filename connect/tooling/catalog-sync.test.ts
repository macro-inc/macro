import { expect, test } from 'bun:test';
import { join } from 'node:path';
import {
  compareCatalog,
  parseHtmlSections,
  parsePreviewApps,
  readRegistry,
  type CatalogApp,
} from './catalog-sync.ts';

const registry: CatalogApp[] = [
  { id: 'alpha', name: 'Alpha', status: 'live' },
  { id: 'beta', name: 'Beta', status: 'pending' },
];

const page = (
  live = '<li id="alpha">Alpha</li>',
  pending = '<li id="beta">Beta</li>',
) =>
  `<h2>Available (1)</h2><ul>${live}</ul><h2>Not available yet (1)</h2><ul>${pending}</ul>`;

test('the real registry parses every app and matches directory ids', () => {
  const apps = readRegistry(
    join(import.meta.dir, '..', '..', 'crates', 'connect_registry', 'apps'),
  );
  expect(apps.length).toBeGreaterThan(40);
  expect(new Set(apps.map((app) => app.id)).size).toBe(apps.length);
  // Superseded by `datadog`'s US5 site: served by id, never listed.
  expect(apps.map((app) => app.id)).not.toContain('datadog_us5');
  expect(apps.map((app) => app.id)).toContain('datadog');
  expect(
    apps.every((app) => app.name && ['live', 'pending'].includes(app.status)),
  ).toBe(true);
});

test('preview list is read without neighboring Pulumi keys', () => {
  const yaml = `config:
  macro-connect:previewApps:
    - beta
    - gamma # consent check
  macro-connect:publicHost: connect.dev.macro.com
    - not_a_preview
`;
  expect([...parsePreviewApps(yaml)]).toEqual(['beta', 'gamma']);
  expect([
    ...parsePreviewApps('config:\n  macro-connect:publicHost: example.com\n'),
  ]).toEqual([]);
});

test('matching JSON and HTML pass', () => {
  expect(compareCatalog(registry, registry, page())).toEqual([]);
  expect(parseHtmlSections(page()).rows).toEqual([
    { id: 'alpha', section: 'live' },
    { id: 'beta', section: 'pending' },
  ]);
});

test('missing and extra JSON apps are named', () => {
  const differences = compareCatalog(
    registry,
    [registry[0], { id: 'gamma', name: 'Gamma', status: 'live' }],
    page(),
  );
  expect(differences).toContain('JSON missing: beta');
  expect(differences).toContain('JSON extra: gamma');
});

test('name and status drift are reported', () => {
  const differences = compareCatalog(
    registry,
    [registry[0], { ...registry[1], name: 'Wrong', status: 'live' }],
    page(),
  );
  expect(differences).toContain('beta: JSON name "Wrong", expected "Beta"');
  expect(differences).toContain('beta: JSON status "live", expected "pending"');
});

test('a preview app is expected live in JSON and HTML', () => {
  const served = [registry[0], { ...registry[1], status: 'live' }];
  const html =
    '<h2>Available (2)</h2><ul><li id="alpha"></li><li id="beta"></li></ul>';
  expect(compareCatalog(registry, served, html, new Set(['beta']))).toEqual([]);
  expect(
    compareCatalog(registry, registry, page(), new Set(['beta'])),
  ).toContain('beta: JSON status "pending", expected "live"');
});

test('a row in the wrong section fails', () => {
  const html = page('<li id="alpha"></li><li id="beta"></li>', '');
  expect(compareCatalog(registry, registry, html)).toContain(
    'beta: HTML section live, expected pending',
  );
});

test('duplicate and extra HTML rows fail', () => {
  const html = page(
    '<li id="alpha"></li><li id="alpha"></li><li id="gamma"></li>',
  );
  const differences = compareCatalog(registry, registry, html);
  expect(differences).toContain('alpha: HTML has 2 rows, expected 1');
  expect(differences).toContain('HTML extra row: gamma (1)');
});

test('an unquoted extra HTML id fails', () => {
  const differences = compareCatalog(
    registry,
    registry,
    page('<li id="alpha"></li><li id=gamma></li>'),
  );
  expect(differences).toContain(
    'HTML has 1 unquoted or malformed li id attributes',
  );
});

test('heading counts are checked', () => {
  expect(
    compareCatalog(
      registry,
      registry,
      page().replace('Available (1)', 'Available (2)'),
    ),
  ).toContain('HTML Available count 2, expected 1');
});
