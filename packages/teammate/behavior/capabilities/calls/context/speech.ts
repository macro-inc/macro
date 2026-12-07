/**
 * A call's ears and voice: LiveKit Inference (Deepgram Nova-3 and Aura-2),
 * reached through Macro's speech gateway, which holds the project's keys and
 * bills the team. A call's process has no Macro key either: it opens the
 * socket on the agent's relay (`context/relay.ts`), which adds the key.
 *
 * LiveKit's inference classes sign their own token from a LiveKit key; these
 * override only `connectWs`, so the socket goes to the relay with the relay's
 * capability. Classes, because LiveKit's session takes instances of its own.
 */
import { inference } from '@livekit/agents';
import type WebSocket from 'ws';
import type { Voice } from '../voices.ts';
import {
  encoding,
  hearing,
  openSpeech,
  type SpeechRelay,
  speaking,
  sttModel,
  sttRate,
  ttsModel,
  ttsRate,
} from './speech-socket.ts';

/** LiveKit's constructor wants these; the relay, not LiveKit, authenticates. */
const unused = { apiKey: 'macro-relay', apiSecret: 'macro-relay' };

export const gatewayStt = (
  relay: SpeechRelay,
  name: string
): inference.STT<'deepgram/nova-3'> => {
  const create = hearing(name);
  return new (class extends inference.STT<'deepgram/nova-3'> {
    override connectWs(timeout: number): Promise<WebSocket> {
      return openSpeech(relay, 'stt', create, timeout);
    }
  })({
    model: sttModel,
    language: 'en',
    sampleRate: sttRate,
    encoding,
    ...unused,
    modelOptions: create.settings.extra,
  });
};

export const gatewayTts = (
  relay: SpeechRelay,
  voice: Voice
): inference.TTS<'deepgram/aura-2'> => {
  const create = speaking(voice);
  return new (class extends inference.TTS<'deepgram/aura-2'> {
    override connectWs(timeout: number): Promise<WebSocket> {
      return openSpeech(relay, 'tts', create, timeout);
    }
  })({
    model: ttsModel,
    voice: voice.voice,
    language: voice.language,
    sampleRate: ttsRate,
    encoding,
    ...unused,
  });
};
