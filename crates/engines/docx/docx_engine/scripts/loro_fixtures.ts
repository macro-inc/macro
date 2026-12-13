/**
 * Writes the Loro fixtures `collab::loro`'s tests read: shared documents as
 * the web editor writes them, with what the web editor reads back from them.
 * The server's reader is checked against the browser's own code, not
 * against a second Rust copy of it.
 *
 *   bun crates/engines/docx/docx_engine/scripts/loro_fixtures.ts <docx_engine wasm package dir>
 *
 * from the repository root, with `loro-crdt` installed and the wasm package
 * built (`just build-docx-engine-wasm` in `apps/web` puts it in
 * `apps/web/src/lib/core/docx-engine/wasm`).
 *
 * Output, in `crates/engines/docx/docx_engine/tests/fixtures/loro/`:
 * - `nda.loro`: `mutual-nda.docx` seeded by `writeCollabState`, then a second
 *   peer types into its first paragraph and adds a paragraph after it.
 *   `nda.json` is `readCollabState` of it, each part given by its length in
 *   UTF-16 units (the parts are most of the state; they are copied verbatim).
 *   `nda-texts.json` is `sharedParagraphTexts`.
 * - `v1.loro`: a two-paragraph document in the first format; `v1.json` is
 *   `readV1State` of it.
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { LoroDoc, LoroMap, LoroText } from 'loro-crdt';
import {
  DOCX_LORO_CONTAINERS,
  readCollabState,
  sharedParagraphTexts,
  writeCollabState,
} from '../../../../../apps/web/src/features/block-write/core/docx-loro';

const LEGACY_CONTAINERS = {
  blocks: 'docxBlocks',
  order: 'docxOrder',
  parts: 'docxParts',
} as const;

function stringEntries(map: LoroMap): Record<string, string> {
  const out: Record<string, string> = {};
  for (const key of map.keys()) {
    const value = map.get(key);
    if (typeof value === 'string') out[key] = value;
  }
  return out;
}

function readV1State(doc: LoroDoc) {
  const blocks = stringEntries(doc.getMap(LEGACY_CONTAINERS.blocks));
  const keys = stringEntries(doc.getMap(LEGACY_CONTAINERS.order));
  const order = Object.entries(keys)
    .filter(([id]) => id in blocks)
    .sort(([ia, ka], [ib, kb]) =>
      ka < kb ? -1 : ka > kb ? 1 : ia < ib ? -1 : ia > ib ? 1 : 0
    )
    .map(([id]) => id);
  return {
    order,
    blocks,
    parts: stringEntries(doc.getMap(LEGACY_CONTAINERS.parts)),
  };
}

const wasmDir = process.argv[2];
if (!wasmDir) throw new Error('usage: loro_fixtures.ts <wasm package dir>');
const engine = await import(resolve(wasmDir, 'docx_engine.js'));
engine.initSync({
  module: readFileSync(join(wasmDir, 'docx_engine_bg.wasm')),
});

const fixtures = 'crates/engines/docx/docx_engine/tests/fixtures';
const out = join(fixtures, 'loro');

function write(name: string, doc: LoroDoc, read: unknown) {
  writeFileSync(join(out, `${name}.loro`), doc.export({ mode: 'snapshot' }));
  writeFileSync(join(out, `${name}.json`), `${JSON.stringify(read, null, 1)}\n`);
}

// The seed, as the first editor to open the upload writes it.
const opened = new engine.DocxDocument(
  readFileSync(join(fixtures, 'mutual-nda.docx'))
);
const seeded = new LoroDoc();
seeded.setPeerId(1n);
writeCollabState(seeded, JSON.parse(opened.collabState()));

// A second peer edits: typing into the first non-empty paragraph and a new
// paragraph right after it, as the editor's `writeChanges` stores them.
const peer = new LoroDoc();
peer.setPeerId(2n);
peer.import(seeded.export({ mode: 'snapshot' }));
const state = readCollabState(peer);
const first = state.blocks.find(
  (block) =>
    block.k === 'p' &&
    block.p === '' &&
    (block.t ?? []).some((op) => 'insert' in op && op.insert.trim())
);
if (!first) throw new Error('the fixture has no paragraph with text');
const blocks = peer.getMap(DOCX_LORO_CONTAINERS.blocks);
const text = (blocks.get(first.id) as LoroMap).get('t') as LoroText;
text.insert(0, 'Edited in Macro: ');
const added = blocks.setContainer('fixture-added', new LoroMap());
added.set('k', 'p');
added.set('p', '');
added.set('o', `${first.o}V`);
added.set('a', '');
added.set('x', first.x);
added
  .setContainer('t', new LoroText())
  .applyDelta([{ insert: 'A paragraph added in Macro.' }]);
peer.commit();
seeded.import(peer.export({ mode: 'update' }));
const read = readCollabState(seeded);
write('nda', seeded, {
  ...read,
  parts: Object.fromEntries(
    Object.entries(read.parts).map(([name, value]) => [name, value.length])
  ),
});
writeFileSync(
  join(out, 'nda-texts.json'),
  `${JSON.stringify(sharedParagraphTexts(seeded), null, 1)}\n`
);

// The first format: the body's top-level elements by id, their order, and
// every other part verbatim.
const v1 = new LoroDoc();
v1.setPeerId(3n);
const w = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"';
const parts = v1.getMap(LEGACY_CONTAINERS.parts);
parts.set(
  '[Content_Types].xml',
  '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>'
);
parts.set(
  '_rels/.rels',
  '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>'
);
parts.set(
  'word/document.xml',
  `<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document ${w}><w:body><!--macro-docx-blocks--><w:sectPr/></w:body></w:document>`
);
const legacyBlocks = v1.getMap(LEGACY_CONTAINERS.blocks);
legacyBlocks.set('b', '<w:p><w:r><w:t>Second, typed last.</w:t></w:r></w:p>');
legacyBlocks.set('a', '<w:p><w:r><w:t>First in order.</w:t></w:r></w:p>');
const order = v1.getMap(LEGACY_CONTAINERS.order);
order.set('b', 'a1');
order.set('a', 'a0');
v1.getMap(DOCX_LORO_CONTAINERS.meta).set('formatVersion', 1);
v1.commit();
write('v1', v1, readV1State(v1));
