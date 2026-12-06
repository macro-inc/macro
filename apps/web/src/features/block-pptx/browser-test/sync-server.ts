/**
 * The real sync service for browser tests: the compiled Rust Worker in an
 * isolated Miniflare instance, with a document JWT signed by its test secret.
 * Build the Worker first: `(\cd services/sync_service && just worker-build)`.
 */

import { createHmac } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { createServer, type IncomingMessage } from 'node:http';
import type { AddressInfo } from 'node:net';
import { fileURLToPath } from 'node:url';
import { Miniflare } from 'miniflare';

const root = fileURLToPath(new URL('../../../../../../', import.meta.url));
const SECRET = 'local';

/** A document-scoped JWT for `user`. */
export function syncToken(documentId: string, user: string, access = 'edit') {
  const encode = (value: unknown) =>
    Buffer.from(JSON.stringify(value)).toString('base64url');
  const header = encode({ alg: 'HS256', typ: 'JWT' });
  const payload = encode({
    document_id: documentId,
    user_id: user,
    access_level: access,
    exp: Math.floor(Date.now() / 1000) + 3600,
  });
  const signature = createHmac('sha256', SECRET)
    .update(`${header}.${payload}`)
    .digest('base64url');
  return `${header}.${payload}.${signature}`;
}

/** Boots the Worker; resolves with its base URL (ending in `/`). */
export async function startSyncServer() {
  const syncPath = `${root}services/sync_service`;
  const server = new Miniflare({
    host: '127.0.0.1',
    port: 0,
    scriptPath: `${syncPath}/build/worker/shim.mjs`,
    modules: true,
    modulesRoot: syncPath,
    modulesRules: [
      { type: 'ESModule', include: ['**/build/index.js'] },
      { type: 'CompiledWasm', include: ['**/*.wasm'], fallthrough: true },
    ],
    compatibilityDate: '2025-03-05',
    durableObjects: {
      DOCUMENT_SYNC_SESSION: {
        className: 'DocumentSyncSession',
        useSQLite: true,
      },
    },
    d1Databases: { USER_PEER_MAPPING: 'pptx-test' },
    r2Buckets: { DOCUMENT_SNAPSHOT_BUCKET: 'pptx-test' },
    kvNamespaces: {
      DOCUMENT_VERSIONING_KV: 'versions',
      SNAPSHOT_STORE_KV: 'snapshots',
    },
    bindings: {
      DOCUMENT_PERMISSIONS_SECRET: SECRET,
      INTERNAL_API_SECRET_KEY: 'INTERNAL_API_SECRET',
      INTERNAL_API_SECRET: SECRET,
      SPS_API_SECRET_KEY: SECRET,
      SPS_URL: 'http://discard.test',
      local: true,
    },
    outboundService: async () => new Response(null, { status: 204 }),
  });
  const url = (await server.ready).toString();
  const db = await server.getD1Database('USER_PEER_MAPPING');
  // Every migration, in order, as `wrangler d1 migrations apply` runs them: a
  // Worker that writes a column a newer migration added fails every request.
  const migrations = `${syncPath}/database/user-peer-mapping/migrations`;
  for (const file of readdirSync(migrations)
    .filter((name) => name.endsWith('.sql'))
    .sort()) {
    const sql = readFileSync(`${migrations}/${file}`, 'utf8');
    for (const statement of sql
      .split(';')
      .map((part) => part.trim())
      .filter(Boolean))
      await db.prepare(statement).run();
  }
  return { server, url };
}

async function body(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) chunks.push(chunk as Buffer);
  return Buffer.concat(chunks);
}

/**
 * The stored file's versions, as the storage service keeps them: every
 * document starts as `deck` at version 1, and a save is stored only on top of
 * the version it names (`409` with the latest otherwise).
 *
 * - `GET /{document}/latest` → `{version, bytes}` (base64)
 * - `GET /{document}/{version}` → that version's bytes
 * - `PUT /{document}?expectedVersion=n` (body: the file) → `{version}` or `409 {latestVersion}`
 */
export async function startFileStore(deck: string) {
  const deckBytes = readFileSync(
    `${root}crates/engines/pptx_engine/tests/corpus/${deck}`
  );
  const documents = new Map<string, Buffer[]>();
  const versions = (id: string) => {
    let list = documents.get(id);
    if (!list) {
      list = [deckBytes];
      documents.set(id, list);
    }
    return list;
  };
  const server = createServer(async (request, response) => {
    response.setHeader('Access-Control-Allow-Origin', '*');
    response.setHeader('Access-Control-Allow-Methods', 'GET, PUT');
    response.setHeader('Access-Control-Allow-Headers', 'Content-Type');
    const url = new URL(request.url ?? '/', 'http://files');
    const [id, which] = url.pathname.slice(1).split('/');
    const json = (status: number, value: unknown) => {
      response.writeHead(status, { 'Content-Type': 'application/json' });
      response.end(JSON.stringify(value));
    };
    if (request.method === 'OPTIONS') return response.end();
    const list = versions(id);
    if (request.method === 'PUT') {
      const file = await body(request);
      const expected = Number(url.searchParams.get('expectedVersion'));
      if (expected !== list.length)
        return json(409, { latestVersion: list.length });
      list.push(file);
      return json(200, { version: list.length });
    }
    if (which === 'latest')
      return json(200, {
        version: list.length,
        bytes: list[list.length - 1].toString('base64'),
      });
    const file = list[Number(which) - 1];
    if (!file) return json(404, {});
    response.writeHead(200, { 'Content-Type': 'application/octet-stream' });
    response.end(file);
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as AddressInfo;
  return {
    url: `http://127.0.0.1:${port}/`,
    /** Every stored version of `id`, oldest first. */
    versions: (id: string) => versions(id).map((file) => new Uint8Array(file)),
    close: () => new Promise((resolve) => server.close(resolve)),
  };
}

/** The fixture URL for one collaborator on `documentId`. */
export function collaboratorUrl(
  base: string,
  serverUrl: string,
  documentId: string,
  user: string,
  deck: string,
  files?: string
) {
  const token = syncToken(documentId, user);
  return `${base}/?${new URLSearchParams({
    deck,
    document: documentId,
    worker: serverUrl,
    socket: `${serverUrl.replace('http:', 'ws:')}document/${documentId}/connect?token=${token}`,
    token,
    user,
    ...(files ? { files } : {}),
  })}`;
}
