import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { StaticImage } from '../images/image';
import { StaticVideo } from './video';

/**
 * A static file link: `<base>/file/<uuid>`. Only the path is matched: the base
 * a link carries is the public static file address, which can differ from the
 * SDK's `static-files` host (a local stack's proxy).
 */
const STATIC_FILE_PATH =
  /\/file\/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\/?$/i;

/** The static file id a static file link names, or `undefined` for any other URL. */
export function staticFileId(url: string): string | undefined {
  return URL.parse(url.trim())?.pathname.match(STATIC_FILE_PATH)?.[1];
}

/**
 * A file in Macro's static file storage: a file someone attached to a prompt
 * or a message (named by a `https://static-file-service.macro.com/file/<id>`
 * link), or one made with `macro.files.createUpload()`. Read its bytes with
 * {@link StaticFile.bytes}, or attach it to a message as an image or video.
 * It is not a document: never mention its `id` as one.
 */
export class StaticFile {
  protected constructor(
    private readonly client: MacroClient,
    /** Static file id. */
    readonly id: string,
    /** Permanent URL of the file's bytes. */
    readonly url: string,
  ) {}

  /** A handle to a file already in static file storage. */
  static byId(client: MacroClient, id: string): StaticFile {
    return new StaticFile(
      client,
      id,
      `${client.hosts['static-files']}/file/${id}`,
    );
  }

  /**
   * The file's bytes, whole. Unpack, parse or decode them in the program, or
   * store them as a document with `macro.documents.upload()`.
   *
   * @example Read a CSV attached to the prompt.
   * ```ts
   * const file = macro.files.byUrl(attachmentUrl);
   * const rows = (await file.text()).split('\n');
   * ```
   *
   * @readonly
   * @mcp-exclude Returns raw bytes; MCP calls carry JSON only.
   */
  async bytes(): Promise<Uint8Array<ArrayBuffer>> {
    const data = unwrap(
      await this.client.staticFiles.getFileDocumentation({
        path: { file_id: this.id },
        parseAs: 'arrayBuffer',
      }),
    );
    if (!(data instanceof ArrayBuffer))
      throw new MacroError(`static file ${this.id} returned no bytes`);
    return new Uint8Array(data);
  }

  /**
   * The file's contents decoded as UTF-8 text, for text files such as CSV,
   * Markdown, JSON or HTML.
   *
   * @readonly
   */
  async text(): Promise<string> {
    return new TextDecoder().decode(await this.bytes());
  }

  /**
   * This file as an image, to attach with `channel.send(text, { images })` or
   * show with `toMarkdown()`. Pass its pixel size when you know it.
   *
   * @readonly
   */
  asImage(size?: { width: number; height: number }): StaticImage {
    return StaticImage.byId(this.client, this.id, size);
  }

  /**
   * This file as a video, to attach with `channel.send(text, { videos })`.
   * Pass its pixel size when you know it; Macro reads it from the file
   * otherwise.
   *
   * @readonly
   */
  asVideo(size?: { width: number; height: number }): StaticVideo {
    return StaticVideo.byId(this.client, this.id, size);
  }

  /** Serialize the file reference without its client. */
  toJSON() {
    return { id: this.id, url: this.url };
  }
}
