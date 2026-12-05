/**
 * The speech gateway's sockets, without LiveKit: opening one on the agent's
 * relay, and what hearing and speaking ask for. A call's LiveKit classes
 * (`speech.ts`) and a listening session (`capabilities/listening`) both open
 * them here, so neither needs the other's dependencies.
 */
import WebSocket from 'ws';
import { keyHeader } from '../../../context/relay.ts';
import type { Voice } from '../voices.ts';

/** The relay a call's process reaches Macro through. */
export type SpeechRelay = { readonly url: string; readonly token: string };

export const sttModel = 'deepgram/nova-3';
export const ttsModel = 'deepgram/aura-2';
export const sttRate = 16_000;
export const ttsRate = 24_000;
export const encoding = 'pcm_s16le';

/** Opens a speech socket on the relay and sends its `session.create`. */
export const openSpeech = (
  relay: SpeechRelay,
  path: 'stt' | 'tts',
  create: object,
  timeoutMs: number
): Promise<WebSocket> =>
  new Promise((resolve, reject) => {
    const socket = new WebSocket(
      `${relay.url.replace(/^http/, 'ws')}/speech/${path}`,
      { headers: { [keyHeader]: relay.token } }
    );
    const timer = setTimeout(() => {
      socket.terminate();
      reject(new Error(`speech ${path} didn't open within ${timeoutMs}ms`));
    }, timeoutMs);
    socket.once('open', () => {
      clearTimeout(timer);
      socket.send(JSON.stringify({ type: 'session.create', ...create }));
      resolve(socket);
    });
    socket.once('error', (error) => {
      clearTimeout(timer);
      reject(error);
    });
  });

/** What hearing asks for: Deepgram's options, and the agent's name as a keyterm so it's spelled right. */
export const hearing = (name: string) => ({
  model: sttModel,
  language: 'en',
  settings: {
    encoding,
    sample_rate: String(sttRate),
    extra: {
      endpointing: 300,
      interim_results: true,
      smart_format: true,
      // Documented by LiveKit Inference, missing from the pinned SDK's option type.
      utterance_end: true,
      keyterm: name,
    },
  },
});

/** What speaking asks for, in the agent's voice. */
export const speaking = ({ voice, language }: Voice) => ({
  model: ttsModel,
  voice,
  language,
  sample_rate: String(ttsRate),
  encoding,
  extra: {},
});
