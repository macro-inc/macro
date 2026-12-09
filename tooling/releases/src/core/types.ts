export type LocalFile = {
  name: string;
  path: string;
  size: number;
  sha256: string;
  text?: string;
};

export type LocalFiles = ReadonlyMap<string, LocalFile>;

type Release = {
  tag: string;
  retainUntil?: Date;
};

export type DesktopRelease = Release & {
  target: 'desktop';
  baseUrl: string;
  tauriConfig: string;
};
export type MacrodRelease = Release & { target: 'macrod'; baseUrl: string };
export type AndroidRelease = Release & { target: 'android'; baseUrl: string };
export type ReleaseRequest =
  | DesktopRelease
  | MacrodRelease
  | AndroidRelease
  | (Release & { target: 'cef-codecs' });

export type RemoteState = {
  keys: ReadonlySet<string>;
  hashes: ReadonlyMap<string, string>;
  pointerText?: string;
};

export type ImmutableUploadOp = {
  key: string;
  file: LocalFile;
  contentType: string;
  retainUntil?: Date;
};

export type CopyOp = {
  source: string;
  key: string;
  contentType: string;
  filename: string;
};

export type PointerUploadOp = {
  key: string;
  contentType: string;
  body: { text: string } | { file: LocalFile };
};

export type Promotion = {
  copies: CopyOp[];
  pointerUploads: PointerUploadOp[];
  invalidationPaths: string[];
  note?: string;
};

export type PublishPlan = Promotion & {
  skips: string[];
  immutableUploads: ImmutableUploadOp[];
};

export class ImmutableConflictError extends Error {
  constructor(readonly key: string) {
    super(
      `Immutable release artifact ${key} already exists with different content`
    );
    this.name = 'ImmutableConflictError';
  }
}

export class ChecksumMismatchError extends Error {
  constructor(readonly filename: string) {
    super(`SHA-256 mismatch for ${filename}`);
    this.name = 'ChecksumMismatchError';
  }
}

export class ManifestValidationError extends Error {
  constructor(message: string, cause?: unknown) {
    super(message, { cause });
    this.name = 'ManifestValidationError';
  }
}
