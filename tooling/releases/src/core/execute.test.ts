import { expect, test } from 'bun:test';
import { executePublish } from './execute.ts';
import {
  type CdnPort,
  ConditionalWriteConflict,
  type StoragePort,
} from './ports.ts';
import {
  type CopyOp,
  ImmutableConflictError,
  type ImmutableUploadOp,
  type LocalFile,
  type PointerUploadOp,
} from './types.ts';

class MemoryStorage implements StoragePort, CdnPort {
  readonly writes: string[] = [];
  readonly hashes = new Map<string, string>();
  readonly pointers = new Map<string, string>();
  readonly concurrentWrites = new Map<string, string>();

  async listPrefix(prefix: string) {
    return [...this.hashes.keys(), ...this.pointers.keys()].filter((key) =>
      key.startsWith(prefix)
    );
  }

  async getText(key: string) {
    const pointer = this.pointers.get(key);
    if (pointer === undefined) throw new Error(`Missing pointer ${key}`);
    return pointer;
  }

  async getSha256(key: string) {
    const sha = this.hashes.get(key);
    if (sha === undefined) throw new Error(`Missing artifact ${key}`);
    return sha;
  }

  async putImmutable(op: ImmutableUploadOp) {
    this.writes.push(op.key);
    const conflict = this.concurrentWrites.get(op.key);
    if (conflict) {
      this.hashes.set(op.key, conflict);
      throw new ConditionalWriteConflict(op.key);
    }
    if (this.hashes.has(op.key))
      throw new Error(`Write-once violation for ${op.key}`);
    this.hashes.set(op.key, op.file.sha256);
  }

  async copy(op: CopyOp) {
    this.hashes.set(op.key, await this.getSha256(op.source));
    this.writes.push(op.key);
  }

  async putPointer(op: PointerUploadOp) {
    this.writes.push(op.key);
    this.pointers.set(
      op.key,
      'text' in op.body ? op.body.text : op.body.file.path
    );
  }

  async invalidate(paths: string[]) {
    this.writes.push(...paths);
  }
}

const request = {
  target: 'desktop',
  tag: 'v2026.1.2.3',
  baseUrl: 'https://releases.macro.com',
  tauriConfig: '{"bundle":{"macOS":{"minimumSystemVersion":"14.0"}}}',
} as const;
const prefix = 'desktop/releases/v2026.1.2.3/';
const artifact = 'Macro-2026.102.3-x86_64-linux.AppImage';
const manifest = 'linux-x86_64.release.json';
const hash = 'a'.repeat(64);
const files = new Map<string, LocalFile>([
  [artifact, { name: artifact, path: artifact, size: 12, sha256: hash }],
  [
    manifest,
    {
      name: manifest,
      path: manifest,
      size: 64,
      sha256: hash,
      text: '{"enabled":true,"version":"2026.102.3","nativeBuild":202601020003}',
    },
  ],
  [
    `${artifact}.sig`,
    {
      name: `${artifact}.sig`,
      path: `${artifact}.sig`,
      size: 3,
      sha256: hash,
      text: 'sig',
    },
  ],
]);
const silent = () => {};

test('publishes the binary, companions, alias and pointer before invalidating', async () => {
  const storage = new MemoryStorage();
  await executePublish(request, files, {
    storage,
    cdn: storage,
    dryRun: false,
    log: silent,
  });

  expect(storage.writes[0]).toBe(prefix + artifact);
  expect(storage.writes.slice(1, 3).sort()).toEqual(
    [`${prefix}${artifact}.sig`, prefix + manifest].sort()
  );
  expect(storage.writes.slice(3)).toEqual([
    'desktop/stable/Macro-linux-x86_64.AppImage',
    'desktop/stable/latest.json',
    '/desktop/stable/*',
  ]);
});

test('dry-run reads existing state, logs the plan and performs no writes', async () => {
  const storage = new MemoryStorage();
  const key = prefix + artifact;
  storage.hashes.set(key, hash);
  const logs: string[] = [];
  const plan = await executePublish(request, files, {
    storage,
    cdn: storage,
    dryRun: true,
    log: (line) => logs.push(line),
  });

  expect(plan.skips).toEqual([key]);
  expect(storage.writes).toEqual([]);
  expect(logs).toContain('[dry run] Invalidate /desktop/stable/*');
});

test('an identical concurrent upload can safely continue through promotion', async () => {
  const storage = new MemoryStorage();
  const key = prefix + artifact;
  storage.concurrentWrites.set(key, hash);
  const logs: string[] = [];
  await executePublish(request, files, {
    storage,
    cdn: storage,
    dryRun: false,
    log: (line) => logs.push(line),
  });

  expect(storage.hashes.get(key)).toBe(hash);
  expect(storage.pointers.has('desktop/stable/latest.json')).toBe(true);
  expect(
    logs.some((line) => line.includes('created by another publisher'))
  ).toBe(true);
});

test('different bytes from a concurrent writer abort before companions or mutable operations', async () => {
  const storage = new MemoryStorage();
  const key = prefix + artifact;
  storage.concurrentWrites.set(key, 'different');
  await expect(
    executePublish(request, files, {
      storage,
      cdn: storage,
      dryRun: false,
      log: silent,
    })
  ).rejects.toThrow(ImmutableConflictError);
  expect(storage.writes).toEqual([key]);
  expect(storage.pointers.size).toBe(0);
});
