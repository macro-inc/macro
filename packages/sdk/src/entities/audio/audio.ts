import type { MacroClient } from '../../utils/client';

/**
 * An audio file in static file storage, such as a voice memo uploaded with
 * `macro.audio.upload()`. Attach it to a channel message with
 * `channel.send(text, { audio: [clip] })`, where it plays inline. It is not a
 * document: never mention its `id` as one.
 */
export class StaticAudio {
  protected constructor(
    /** Static file id. */
    readonly id: string,
    /** Permanent URL of the audio bytes. */
    readonly url: string,
  ) {}

  /** A handle to an audio file already in static file storage. */
  static byId(client: MacroClient, id: string): StaticAudio {
    return new StaticAudio(id, `${client.hosts['static-files']}/file/${id}`);
  }
}
