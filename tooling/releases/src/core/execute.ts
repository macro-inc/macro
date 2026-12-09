import { match, P } from 'ts-pattern';
import { immutableFiles, planPublish, releaseLayout } from './plan.ts';
import {
  type CdnPort,
  ConditionalWriteConflict,
  type StoragePort,
} from './ports.ts';
import { desktopReferenceKeys } from './targets/desktop.ts';
import {
  ImmutableConflictError,
  type LocalFiles,
  type ReleaseRequest,
  type RemoteState,
} from './types.ts';

async function readRemote(
  request: ReleaseRequest,
  files: LocalFiles,
  storage: StoragePort
): Promise<RemoteState> {
  const { prefix, pointer } = releaseLayout(request);
  const local = immutableFiles(request, files);
  const keys = new Set(await storage.listPrefix(prefix));
  const hashes = new Map<string, string>();
  for (const { name } of local) {
    const key = prefix + name;
    if (keys.has(key)) hashes.set(key, await storage.getSha256(key));
  }

  // Prefix-scoped ListBucket can make HeadObject return 403 for a missing key.
  const pointerText =
    pointer && (await storage.listPrefix(pointer)).includes(pointer)
      ? await storage.getText(pointer)
      : undefined;
  const referenceKeys = match(request)
    .with({ target: 'desktop' }, (desktop) =>
      pointerText === undefined
        ? []
        : desktopReferenceKeys(desktop, pointerText)
    )
    .with({ target: P.union('macrod', 'android', 'cef-codecs') }, () => [])
    .exhaustive();
  for (const key of referenceKeys) {
    if (
      !key.startsWith(prefix) &&
      (await storage.listPrefix(key)).includes(key)
    ) {
      keys.add(key);
    }
  }
  return { keys, hashes, pointerText };
}

type Execution = {
  storage: StoragePort;
  cdn?: CdnPort;
  dryRun: boolean;
  log: (message: string) => void;
};

export async function executePublish(
  request: ReleaseRequest,
  files: LocalFiles,
  { storage, cdn, dryRun, log }: Execution
) {
  const plan = planPublish(
    request,
    files,
    await readRemote(request, files, storage)
  );
  if (plan.invalidationPaths.length && !cdn) {
    throw new Error('A CDN adapter is required for stable release promotion');
  }

  const writeLog = (line: string) => log(dryRun ? `[dry run] ${line}` : line);
  for (const key of plan.skips)
    log(`Skipping identical immutable artifact ${key}`);
  if (plan.note) log(plan.note);

  for (const op of plan.immutableUploads) {
    writeLog(
      `Upload immutable ${op.file.path} -> ${op.key}${op.retainUntil ? ` (retain until ${op.retainUntil.toISOString()})` : ''}`
    );
    if (dryRun) continue;
    try {
      await storage.putImmutable(op);
    } catch (error) {
      if (!(error instanceof ConditionalWriteConflict)) throw error;
      if (!(await storage.listPrefix(op.key)).includes(op.key)) throw error;
      if ((await storage.getSha256(op.key)) !== op.file.sha256) {
        throw new ImmutableConflictError(op.key);
      }
      log(
        `Skipping identical immutable artifact ${op.key} created by another publisher`
      );
    }
  }
  for (const op of plan.copies) {
    writeLog(`Copy ${op.source} -> ${op.key}`);
    if (!dryRun) await storage.copy(op);
  }
  for (const op of plan.pointerUploads) {
    writeLog(`Upload pointer ${op.key}`);
    if (!dryRun) await storage.putPointer(op);
  }
  if (plan.invalidationPaths.length) {
    writeLog(`Invalidate ${plan.invalidationPaths.join(', ')}`);
    if (!dryRun) await cdn?.invalidate(plan.invalidationPaths);
  }
  return plan;
}
