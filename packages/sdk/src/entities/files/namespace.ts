import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { StaticFile, staticFileId } from './file';

/** The file {@link FilesNamespace.createUpload} reserves storage for. */
export interface CreateFileUploadOptions {
  /** The file's name, such as `walkthrough.mp4`. */
  fileName: string;
  /** Its MIME type, such as `video/mp4` or `image/webp`. */
  contentType: string;
  /** Its exact size in bytes; storage refuses a body of any other size. */
  contentLength: number;
}

/** Storage reserved by {@link FilesNamespace.createUpload}. */
export interface FileUpload {
  /** The file, readable once its bytes are uploaded. */
  file: StaticFile;
  /**
   * A URL to `PUT` the bytes to, with the same `Content-Type` header and
   * exactly `contentLength` bytes. It expires two minutes after it is made,
   * so upload right away. It is a credential for this one upload: return it
   * only to make the upload, never put it in a message or document.
   */
  uploadUrl: string;
}

/**
 * Files in Macro's static file storage: files attached to a prompt or a
 * message, and media uploaded to attach to messages.
 *
 * @routing Use when reading a file attached to the prompt or a message (a static file link), or uploading media made outside the program; not documents (`macro.documents`).
 *
 * @agent A file attached to the prompt (other than an image, which you see)
 * reaches you as `Attached file "<name>" (<type>): <url>`, where the URL is a
 * static file link. Read it with
 * `await macro.files.byUrl(url).bytes()` (or `.text()` for text files) and
 * unpack or parse it in the program; never `fetch` the link yourself.
 * Media made outside the program, such as a video rendered on your computer:
 * `macro.files.createUpload({ fileName, contentType, contentLength })`, `PUT`
 * the bytes to `uploadUrl` from where they are within two minutes, then post
 * `file.asVideo()` or `file.asImage()` with `channel.send(text, { videos })`
 * or `{ images }`. Bytes already in the program go through
 * `macro.images.upload()`, `macro.audio.upload()` or `macro.documents.upload()`.
 */
export class FilesNamespace {
  constructor(private readonly client: MacroClient) {}

  /** A handle to a file in static file storage by its id. */
  byId(id: string): StaticFile {
    return StaticFile.byId(this.client, id);
  }

  /**
   * A handle to the file a static file link names, such as the URL of a file
   * attached to the prompt (`https://static-file-service.macro.com/file/<id>`).
   * Throws for any other URL; read web pages with `macro.web.fetch()`.
   *
   * @readonly
   */
  byUrl(url: string): StaticFile {
    const id = staticFileId(url);
    if (!id)
      throw new MacroError(
        `${url} is not a Macro static file link (<static file host>/file/<id>)`,
      );
    return StaticFile.byId(this.client, id);
  }

  /**
   * Reserve storage for a file whose bytes are outside this program, such as
   * a video rendered on your computer, and get a URL to upload them to. `PUT`
   * the bytes to `uploadUrl` with the same `Content-Type` within two minutes,
   * before it expires; the file is then readable, and attachable with
   * `file.asVideo()` or `file.asImage()`. The file is readable by anyone with
   * its link.
   *
   * @example Post a video made on the agent's computer.
   * ```ts
   * const { file, uploadUrl } = await macro.files.createUpload({
   *   fileName: 'walkthrough.mp4',
   *   contentType: 'video/mp4',
   *   contentLength: 20066187,
   * });
   * // Upload from the computer: curl -X PUT -H 'Content-Type: video/mp4' --data-binary @walkthrough.mp4 "$uploadUrl"
   * // then, in a later program:
   * await channel.send('The walkthrough.', { videos: [macro.files.byId(file.id).asVideo()] });
   * ```
   *
   * @write
   */
  async createUpload(options: CreateFileUploadOptions): Promise<FileUpload> {
    const { id, upload_url } = unwrap(
      await this.client.staticFiles.putPresignedUrl({
        body: {
          file_name: options.fileName,
          content_type: options.contentType,
          content_length: options.contentLength,
        },
      }),
    );
    return { file: StaticFile.byId(this.client, id), uploadUrl: upload_url };
  }
}
