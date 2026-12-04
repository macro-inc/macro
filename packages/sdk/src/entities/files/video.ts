import type { MacroClient } from '../../utils/client';

/**
 * A video in static file storage, such as one uploaded with
 * `macro.files.createUpload()`. Attach it to a channel message with
 * `channel.send(text, { videos: [video] })`, where it plays inline. It is not a
 * document: never mention its `id` as one.
 */
export class StaticVideo {
  protected constructor(
    /** Static file id. */
    readonly id: string,
    /** Permanent URL of the video bytes. */
    readonly url: string,
    /** Pixel width, when known; lets messages reserve space. */
    readonly width?: number,
    /** Pixel height, when known. */
    readonly height?: number,
  ) {}

  /**
   * A handle to a video already in static file storage. Pass `width` and
   * `height` when you know them; Macro reads them from the file otherwise.
   */
  static byId(
    client: MacroClient,
    id: string,
    size?: { width: number; height: number },
  ): StaticVideo {
    return new StaticVideo(
      id,
      `${client.hosts['static-files']}/file/${id}`,
      size?.width,
      size?.height,
    );
  }

  /** Serialize the video reference without its client. */
  toJSON() {
    return {
      id: this.id,
      url: this.url,
      width: this.width,
      height: this.height,
    };
  }
}
