import type { CopyOp, ImmutableUploadOp, PointerUploadOp } from './types.ts';

export interface StoragePort {
  listPrefix(prefix: string): Promise<string[]>;
  getText(key: string): Promise<string>;
  getSha256(key: string): Promise<string>;
  putImmutable(op: ImmutableUploadOp): Promise<void>;
  copy(op: CopyOp): Promise<void>;
  putPointer(op: PointerUploadOp): Promise<void>;
}

export interface CdnPort {
  invalidate(paths: string[]): Promise<void>;
}

/** A conditional creation raced with another writer. The caller can check the stored bytes. */
export class ConditionalWriteConflict extends Error {
  constructor(
    readonly key: string,
    cause?: unknown
  ) {
    super(`Conditional write conflicted for ${key}`, { cause });
    this.name = 'ConditionalWriteConflict';
  }
}
