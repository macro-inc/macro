import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { StaticAudio } from './audio';

/** How {@link AudioNamespace.upload} names and types its file. */
export interface UploadAudioOptions {
  /** The file's name, shown on the message, such as `Thalia.wav`. */
  fileName: string;
  /** Its MIME type, such as `audio/wav`, `audio/mpeg` or `audio/webm`. */
  contentType: `audio/${string}`;
}

/**
 * Audio files to attach to messages, where they play inline like a voice
 * memo.
 *
 * @routing Use when sending a voice memo or audio clip in a channel; not speech-to-text or calls.
 */
export class AudioNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Store an audio file, to attach to a channel message with
   * `channel.send(text, { audio: [clip] })`.
   *
   * @example
   * ```ts
   * const clip = await macro.audio.upload(wav, {
   *   fileName: 'Thalia.wav',
   *   contentType: 'audio/wav',
   * });
   * await channel.send('This is how Thalia sounds.', { audio: [clip] });
   * ```
   *
   * @write
   * @mcp-exclude Takes raw audio bytes; MCP calls carry JSON only.
   */
  async upload(
    data: Blob | Uint8Array<ArrayBuffer>,
    options: UploadAudioOptions,
  ): Promise<StaticAudio> {
    const size = data instanceof Blob ? data.size : data.byteLength;
    const { id, upload_url } = unwrap(
      await this.client.staticFiles.putPresignedUrl({
        body: {
          file_name: options.fileName,
          content_type: options.contentType,
          content_length: size,
        },
      }),
    );
    const response = await fetch(upload_url, {
      method: 'PUT',
      headers: { 'Content-Type': options.contentType },
      body: data,
    });
    if (!response.ok)
      throw new MacroError(`audio upload failed with ${response.status}`);
    return StaticAudio.byId(this.client, id);
  }
}
