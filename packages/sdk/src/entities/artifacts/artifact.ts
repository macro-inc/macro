import type {
  ArtifactDatabaseDeclaration,
  ArtifactFileContentResponse,
  ArtifactGalleryEntryResponse,
  ArtifactPropDeclaration,
  ArtifactScene,
  ArtifactVersionResponse,
  ArtifactVersionSummaryResponse,
  SharedReadResponse,
  SharedReadStatus,
} from '../../../generated/storage/types.gen';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import { Database } from '../databases/database';
import type { SavedQuery } from '../databases/saved-query';
import { Document } from '../documents/document';
import type { Project } from '../projects/project';
import type { Routine } from '../routines/routine';
import { User } from '../users/user';

export type { ArtifactPropDeclaration, ArtifactScene, SharedReadStatus };

/** One read an artifact declares or shares, and where it stands. */
export interface ArtifactSharedRead {
  /** The name the page reads it under. */
  name: string;
  /** Waiting for the owner, approved, changed since, or no longer declared. */
  status: SharedReadStatus;
  /** The database the shared rows come from, once approved. */
  databaseName?: string;
  /** How many rows are shared now. */
  rowCount?: number;
  /** When the shared rows were last read. */
  refreshedAt?: string;
  /** Whether the shared rows were frozen at approval. */
  frozen?: boolean;
}

/** A shared read's rows, as its owner shared them. */
export interface ArtifactSharedAnswer {
  /** The query's columns and rows, the same for everyone. */
  result: Record<string, unknown>;
  /** The name of the person who shared it. */
  sharedBy: string;
  /** When the rows were read. */
  refreshedAt: string;
  /** Whether they were frozen at approval. */
  frozen: boolean;
}

/**
 * A page's files by path, relative and `/`-separated (`index.html`,
 * `css/site.css`): text, or bytes for images and fonts. `index.html` is
 * required.
 */
export type ArtifactFiles = Record<string, string | Uint8Array>;

/** One saved version of an artifact. */
export interface ArtifactVersion {
  /** 1 for the first save, one more for each save after. */
  number: number;
  /** Each file's path, SHA-256, size and served content type. */
  files: Record<string, { sha256: string; size: number; contentType: string }>;
  /** Named entry points other than `index.html`. */
  scenes: ArtifactScene[];
  /** What changed, in the publisher's words. */
  message?: string;
  /** The person the version is attributed to. */
  publishedBy: User;
  /** When it was saved, ISO 8601. */
  createdAt: string;
}

/** A version in an artifact's history, without its file table. */
export interface ArtifactVersionSummary {
  /** Its number. */
  number: number;
  /** What changed. */
  message?: string;
  /** The person it is attributed to. */
  publishedBy: User;
  /** When it was saved, ISO 8601. */
  createdAt: string;
  /** How many files it holds. */
  fileCount: number;
  /** Their total size in bytes. */
  totalSize: number;
}

/** One file of a version, read back. */
export interface ArtifactFile {
  /** Its path in the version. */
  path: string;
  /** The content type it is served with. */
  contentType: string;
  /** Its bytes. */
  bytes: Uint8Array;
  /** Its bytes as UTF-8 text, for text files (HTML, CSS, JS, JSON, SVG …). */
  text?: string;
}

/** Where a remix was copied from. */
export interface ArtifactRemixOrigin {
  /** The artifact it was copied from; `undefined` once that one is deleted. */
  artifact?: Artifact;
  /** The version copied. */
  version: number;
}

/** One artifact in the team gallery. */
export interface ArtifactGalleryEntry {
  /** The artifact. */
  artifact: Artifact;
  /** Its name. */
  name: string;
  /** Who owns it and listed it. */
  owner: User;
  /** The version it serves. */
  currentVersion: number;
  /** When that version was saved, ISO 8601. */
  updatedAt: string;
  /** How many artifacts were remixed from it. */
  remixCount: number;
}

/** The gap between runs a refresh declares when none is given, in seconds. */
const DEFAULT_REFRESH_GAP_SECONDS = 300;

/** A routine a page may ask to run now, and how often at most. */
export interface ArtifactRefreshOption {
  /** The routine, which the artifact's owner must own. */
  routine: Routine;
  /**
   * The shortest time between runs, in seconds: 60 to 86,400, 300 when left
   * out. Measured from the routine's latest run, whatever started it.
   */
  gapSeconds?: number;
}

/** What a new version holds. */
export interface ArtifactPageOptions {
  /** Every file of the version; files not listed are not in it. */
  files: ArtifactFiles;
  /** Named entry points, each opening an HTML file of the version. */
  scenes?: ArtifactScene[];
  /** Typed inputs whoever embeds the artifact sets. */
  props?: Record<string, ArtifactPropDeclaration>;
  /**
   * The database the page keeps its own data in: `true` for one of its own,
   * created owned by the artifact's owner at the first save that asks, or a
   * database the owner owns. Once the artifact has one it keeps it; later
   * versions may leave this out.
   */
  database?: true | Database;
  /**
   * Reads the page asks its owner to share with everyone who can open it,
   * by the name the page reads them under: each a saved question. Declaring
   * one shares nothing; it waits until the owner approves it in Macro.
   */
  shared?: Record<string, SavedQuery>;
  /**
   * Routines the page may ask to run now with `macro.refresh(name)`, by that
   * name, so the data they write into the artifact's database is current
   * when someone opens it. Declaring one runs nothing; it waits until the
   * owner approves it in Macro. Names may not repeat a shared read's.
   */
  refresh?: Record<string, ArtifactRefreshOption>;
  /**
   * Connected apps the page calls as the person viewing it, by catalog slug
   * (`stripe`, `linear`), through `macro.apps.get(slug)`. Macro asks each
   * viewer to allow them and to connect the ones they have not, refuses any
   * other app, and shows the person every write before it is made.
   */
  apps?: string[];
  /** What changed, shown in the version history. */
  message?: string;
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

function toBase64(bytes: Uint8Array): string {
  let binary = '';
  for (let start = 0; start < bytes.length; start += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(start, start + 0x8000));
  }
  return btoa(binary);
}

function fromBase64(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

function isText(contentType: string): boolean {
  return (
    contentType.startsWith('text/') ||
    contentType.startsWith('application/json') ||
    contentType.startsWith('application/xml') ||
    contentType.startsWith('image/svg+xml')
  );
}

function pageBody(method: string, opts: ArtifactPageOptions) {
  if (typeof opts.files !== 'object' || opts.files === null)
    throw new MacroError(
      `${method} needs \`files\`, each file's path mapped to its text or bytes.`,
    );
  return {
    files: Object.entries(opts.files).map(([path, content]) => ({
      path,
      contentBase64: toBase64(
        typeof content === 'string' ? encoder.encode(content) : content,
      ),
    })),
    scenes: opts.scenes ?? [],
    declares: {
      props: opts.props ?? {},
      database: declaredDatabase(method, opts.database),
      shared: Object.fromEntries(
        Object.entries(opts.shared ?? {}).map(([name, query]) => [
          name,
          { savedQuery: query.id },
        ]),
      ),
      refresh: Object.fromEntries(
        Object.entries(opts.refresh ?? {}).map(([name, refresh]) => [
          name,
          {
            routine: refresh.routine.id,
            gapSeconds: refresh.gapSeconds ?? DEFAULT_REFRESH_GAP_SECONDS,
          },
        ]),
      ),
      apps: opts.apps ?? [],
    },
    message: opts.message ?? null,
  };
}

function declaredDatabase(
  method: string,
  database: ArtifactPageOptions['database'],
): ArtifactDatabaseDeclaration | null {
  if (database === undefined) return null;
  if (database === true) return true;
  if (database instanceof Database) return database.id;
  throw new MacroError(
    `${method}: \`database\` is \`true\` for a database of the artifact's own, or a Database its owner owns.`,
  );
}

const PAGE_OPTIONS = {
  files: true,
  scenes: true,
  props: true,
  database: true,
  shared: true,
  refresh: true,
  apps: true,
  message: true,
} as const;

/**
 * An artifact: an HTML page, with its CSS, scripts, images and fonts, kept
 * as a Macro document with a history of immutable versions. People open it in
 * Macro, where it runs on an origin of its own and reaches nothing but its own
 * files. Every `Document` method works on it: rename, move, share, delete.
 */
export class Artifact extends Document {
  /** A handle to an artifact by document id. Details load on first access. */
  static byId(client: MacroClient, id: string): Artifact {
    return new Artifact(client, id);
  }

  /**
   * Create an artifact with its first version, shared with the channel it
   * was made in, if any.
   */
  static async create(
    client: MacroClient,
    opts: ArtifactPageOptions & { name: string; project?: Project },
  ): Promise<Artifact> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'artifacts.create takes an options object, { name, files, ... }.',
      );
    rejectUnknownOptions('artifacts.create', opts, {
      ...PAGE_OPTIONS,
      name: true,
      project: true,
    });
    if (typeof opts.name !== 'string' || !opts.name.trim())
      throw new MacroError('artifacts.create needs `name`.');
    const created = unwrap(
      await client.storage.createArtifact({
        body: {
          name: opts.name,
          projectId: opts.project?.id ?? null,
          ...pageBody('artifacts.create', opts),
        },
      }),
    );
    return new Artifact(client, created.documentId);
  }

  /** A gallery listing's entry, with its artifact as a handle. */
  static fromGalleryEntry(
    client: MacroClient,
    entry: ArtifactGalleryEntryResponse,
  ): ArtifactGalleryEntry {
    return {
      artifact: new Artifact(client, entry.documentId),
      name: entry.name,
      owner: User.byId(client, entry.ownerId),
      currentVersion: entry.currentVersion,
      updatedAt: entry.updatedAt,
      remixCount: entry.remixCount,
    };
  }

  private toVersion(version: ArtifactVersionResponse): ArtifactVersion {
    return {
      number: version.number,
      files: version.files,
      scenes: version.scenes,
      message: version.message ?? undefined,
      publishedBy: User.byId(this.client, version.publisher.userId),
      createdAt: version.createdAt,
    };
  }

  /**
   * The version the artifact serves: its highest number.
   *
   * @readonly
   */
  async current(): Promise<ArtifactVersion> {
    const artifact = unwrap(
      await this.client.storage.getArtifact({
        path: { document_id: this.id },
      }),
    );
    return this.toVersion(artifact.current);
  }

  /**
   * One version's file table and scenes.
   *
   * @readonly
   */
  async pageVersion(number: number): Promise<ArtifactVersion> {
    return this.toVersion(
      unwrap(
        await this.client.storage.getArtifactVersion({
          path: { document_id: this.id, number },
        }),
      ),
    );
  }

  /**
   * The artifact's versions, newest first.
   *
   * @readonly
   */
  async versions(): Promise<ArtifactVersionSummary[]> {
    const { versions } = unwrap(
      await this.client.storage.listArtifactVersions({
        path: { document_id: this.id },
      }),
    );
    return versions.map((summary: ArtifactVersionSummaryResponse) => ({
      number: summary.number,
      message: summary.message ?? undefined,
      publishedBy: User.byId(this.client, summary.publisher.userId),
      createdAt: summary.createdAt,
      fileCount: summary.fileCount,
      totalSize: summary.totalSize,
    }));
  }

  /**
   * Every file of a version with its content: read them before changing the
   * page, then publish the whole changed set.
   *
   * @readonly
   */
  async files(opts?: { version?: number }): Promise<ArtifactFile[]> {
    const number = opts?.version ?? (await this.current()).number;
    const { files } = unwrap(
      await this.client.storage.getArtifactVersionFiles({
        path: { document_id: this.id, number },
      }),
    );
    return files.map((file: ArtifactFileContentResponse) => {
      const bytes = fromBase64(file.contentBase64);
      return {
        path: file.path,
        contentType: file.contentType,
        bytes,
        text: isText(file.contentType) ? decoder.decode(bytes) : undefined,
      };
    });
  }

  /**
   * Save a new version, live at once for everyone who can open the artifact.
   * Send every file of the version, changed or not. `baseVersion` is the
   * version the change was made from (the current one when omitted); if
   * someone saved after it, the publish is refused and nothing changes.
   *
   * @write
   */
  async publish(
    opts: ArtifactPageOptions & { baseVersion?: number },
  ): Promise<ArtifactVersion> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'artifact.publish takes an options object, { files, ... }.',
      );
    rejectUnknownOptions('artifact.publish', opts, {
      ...PAGE_OPTIONS,
      baseVersion: true,
    });
    const baseVersion = opts.baseVersion ?? (await this.current()).number;
    return this.toVersion(
      unwrap(
        await this.client.storage.publishArtifactVersion({
          path: { document_id: this.id },
          body: { baseVersion, ...pageBody('artifact.publish', opts) },
        }),
      ),
    );
  }

  /**
   * Save an old version again as the newest. History is kept.
   *
   * @write
   */
  async restoreVersion(
    version: number,
    opts?: { message?: string },
  ): Promise<ArtifactVersion> {
    const baseVersion = (await this.current()).number;
    return this.toVersion(
      unwrap(
        await this.client.storage.restoreArtifactVersion({
          path: { document_id: this.id, number: version },
          body: { baseVersion, message: opts?.message ?? null },
        }),
      ),
    );
  }

  /**
   * Remix the artifact into a new one you own, private to you, with its
   * current files and declarations: build on it with `publish` instead of
   * writing a page from scratch. Its own database, when it keeps one, comes
   * over empty, with the same tables and columns, and its shared reads of
   * that database read the copy; approvals, data and sharing stay with the
   * original, so its owner approves shared reads and refreshes again. Named
   * "<name> remix" unless `name` is given.
   *
   * @write
   */
  async remix(opts?: { name?: string }): Promise<Artifact> {
    if (opts !== undefined)
      rejectUnknownOptions('artifact.remix', opts, { name: true });
    const remixed = unwrap(
      await this.client.storage.remixArtifact({
        path: { document_id: this.id },
        body: { name: opts?.name ?? null },
      }),
    );
    return new Artifact(this.client, remixed.documentId);
  }

  /**
   * The artifact and version this one was remixed from, or `undefined` when
   * it is not a remix.
   *
   * @readonly
   */
  async remixedFrom(): Promise<ArtifactRemixOrigin | undefined> {
    const { remixedFrom } = unwrap(
      await this.client.storage.getArtifact({
        path: { document_id: this.id },
      }),
    );
    if (!remixedFrom) return undefined;
    return {
      artifact: remixedFrom.documentId
        ? new Artifact(this.client, remixedFrom.documentId)
        : undefined,
      version: remixedFrom.version,
    };
  }

  /**
   * The database the artifact keeps its own data in, or `undefined` when it
   * keeps none. Its owner owns it and opens it like any other database, so a
   * routine they own writes it: that is how data from a connected app
   * reaches the page.
   *
   * @readonly
   */
  async database(): Promise<Database | undefined> {
    const artifact = unwrap(
      await this.client.storage.getArtifact({
        path: { document_id: this.id },
      }),
    );
    return artifact.databaseId
      ? Database.byId(this.client, artifact.databaseId)
      : undefined;
  }

  /**
   * Every read the artifact declares or shares, and where each stands:
   * `waiting` for its owner's approval, `approved`, `changed` (a new query
   * waits while the approved one keeps showing) or `undeclared`.
   *
   * @readonly
   */
  async sharedReads(): Promise<ArtifactSharedRead[]> {
    const { reads } = unwrap(
      await this.client.storage.listArtifactSharedReads({
        path: { document_id: this.id },
      }),
    );
    return reads.map((read: SharedReadResponse) => ({
      name: read.name,
      status: read.status,
      databaseName: read.databaseName ?? undefined,
      rowCount: read.rowCount ?? undefined,
      refreshedAt: read.refreshedAt ?? undefined,
      frozen: read.frozen ?? undefined,
    }));
  }

  /**
   * The stored answer of a shared read: the rows its owner shared, the
   * same for everyone who can open the artifact. Refused while the read
   * waits for the owner's approval.
   *
   * @readonly
   */
  async sharedRead(name: string): Promise<ArtifactSharedAnswer> {
    const served = unwrap(
      await this.client.storage.getArtifactSharedRead({
        path: { document_id: this.id, name },
      }),
    );
    return {
      result: served.result,
      sharedBy: served.sharedBy.name,
      refreshedAt: served.refreshedAt,
      frozen: served.frozen,
    };
  }

  /**
   * The artifact's page in the Macro web app.
   *
   * @readonly
   */
  override webUrl(): string {
    return `${this.client.webAppUrl}/app/artifact/${this.id}`;
  }
}
