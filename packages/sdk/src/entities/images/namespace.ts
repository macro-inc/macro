import type {
  GenerateImageAspectRatio,
  GenerateImageReference,
} from '../../../generated/cognition/types.gen';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { Document } from '../documents/document';
import { GeneratedImage, StaticImage } from './image';

export type { GenerateImageAspectRatio };

/** What image to generate. */
export interface GenerateImageOptions {
  /**
   * Description of the image: subject, style (photo, illustration, flat
   * vector...), composition, colours, mood, and any text that must appear.
   */
  prompt: string;
  /**
   * Shape of the image: `square` (1:1, the default), `landscape` (4:3),
   * `portrait` (3:4), `widescreen` (16:9, banners and slides) or `tall`
   * (9:16, phone screens and stories).
   */
  aspectRatio?: GenerateImageAspectRatio;
  /**
   * Up to three images to edit or draw from, in the order the prompt refers
   * to them ("image 1", "image 2"): image documents the caller can view, or
   * static images such as an earlier generation or an attachment.
   */
  referenceImages?: (Document | StaticImage)[];
}

/** An image to store with `macro.images.upload()`. */
export interface UploadImageOptions {
  /** The file's name, such as `checkout.png`. */
  fileName: string;
  /** Its MIME type, such as `image/png`. */
  contentType: string;
  /** Its pixel width, when known. */
  width?: number;
  /** Its pixel height, when known. */
  height?: number;
}

/**
 * Images in static file storage: upload one, or generate one (charged to the
 * acting user's AI allowance).
 *
 * @routing Use when generating or uploading an image to post; not structured output or classification (`macro.ai`).
 */
export class ImagesNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * A handle to an image already in static file storage, such as a profile
   * picture uploaded earlier whose id you saved.
   */
  byId(id: string): StaticImage {
    return StaticImage.byId(this.client, id);
  }

  /**
   * Download an image's bytes as the caller. The response is returned
   * unread, so a caller can cap how much of it to read; check `ok` first.
   * Pass `signal` to stop a slow download.
   *
   * @example
   * const response = await macro.images.download(image);
   * if (response.ok) await Bun.write('image.png', response);
   *
   * @readonly
   * @mcp-exclude Returns the raw bytes; MCP calls carry JSON only.
   */
  download(
    image: StaticImage,
    options?: { signal?: AbortSignal },
  ): Promise<Response> {
    return this.client.fetchAs(image.url, options?.signal);
  }

  /**
   * Store an image as a static file, to attach to a channel message with
   * `channel.send(text, { images: [image] })` or show with `toMarkdown()`.
   * Pass `width` and `height` when you know them, so a message reserves the
   * image's space before it loads. The file is readable by anyone with its
   * link.
   *
   * @example
   * const image = await macro.images.upload(png, {
   *   fileName: 'checkout.png',
   *   contentType: 'image/png',
   *   width: 1280,
   *   height: 720,
   * });
   * await channel.send('Here is the checkout page.', { images: [image] });
   *
   * @write
   * @mcp-exclude Takes raw image bytes; MCP calls carry JSON only.
   */
  async upload(
    data: Blob | Uint8Array<ArrayBuffer>,
    options: UploadImageOptions,
  ): Promise<StaticImage> {
    const { id, upload_url } = unwrap(
      await this.client.staticFiles.putPresignedUrl({
        body: {
          file_name: options.fileName,
          content_type: options.contentType,
          content_length: data instanceof Blob ? data.size : data.byteLength,
        },
      }),
    );
    const response = await fetch(upload_url, {
      method: 'PUT',
      headers: { 'Content-Type': options.contentType },
      body: data,
    });
    if (!response.ok) {
      throw new MacroError(`image upload failed with ${response.status}`);
    }
    const size =
      options.width !== undefined && options.height !== undefined
        ? { width: options.width, height: options.height }
        : undefined;
    return StaticImage.byId(this.client, id, size);
  }

  /**
   * Generate or edit an image with Google's Nano Banana model and store it as
   * a static file. Takes several seconds. Post it with
   * `channel.send(text, { images: [image] })`; the returned width and height
   * let the message reserve space before the image loads.
   *
   * @example
   * const image = await macro.images.generate({
   *   prompt: 'A watercolor lighthouse at dusk',
   *   aspectRatio: 'widescreen',
   * });
   * await channel.send('Fresh off the press', { images: [image] });
   *
   * @write
   */
  async generate(options: GenerateImageOptions): Promise<GeneratedImage> {
    const image = unwrap(
      await this.client.cognition.generateImage({
        body: {
          prompt: options.prompt,
          aspectRatio: options.aspectRatio ?? null,
          referenceImages: (options.referenceImages ?? []).map(toReference),
        },
      }),
    );
    return new GeneratedImage(
      image.staticFileId,
      image.url,
      image.width,
      image.height,
      image.mimeType,
      image.sizeBytes,
      image.note ?? undefined,
    );
  }
}

function toReference(image: Document | StaticImage): GenerateImageReference {
  return image instanceof Document
    ? { type: 'document', id: image.id }
    : { type: 'staticFile', id: image.id };
}
