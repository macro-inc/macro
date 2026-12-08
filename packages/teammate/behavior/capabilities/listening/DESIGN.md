# Listening: design

The agent hears what plays on its computer (its desktop and browser sound)
for up to 10 minutes, in its running process between wakes, the way
`socketListen` keeps a socket: the model is never in the loop while it
listens, only when something matters.

## Shape

One continuous capture, never a loop of snippets: `parec` on the sound
server's monitor of its default sink (`agent.monitor`, the null sink the
browser and a call's screen share already play into), 16 kHz mono PCM16.
Every chunk goes, as it arrives, to three places:

1. **The recording**: `state/log/listening/<id>/recording.wav` (never
   committed), with `result.json` beside it.
2. **Speech**: the speech gateway's streaming transcription
   (`/brain/inference/stt`, Deepgram Nova-3 on LiveKit Inference, the socket
   a call's ears use; `calls/context/speech-socket.ts`), metered per audio
   second against the agent's payer.
3. **Sounds**: overlapping windows of the same stream (10 s, one every 8 s,
   so every sound is heard whole in at least one window and nothing falls
   between two), skipped when silent (RMS gate), sent inline as WAV to the
   `listen` role's model, Gemini 4 Hydrogen, through the brain gateway's
   Gemini route. It names the music and the non-speech sounds and says
   whether the window has what the agent listens for.

`session.ts` holds every decision over ports (`context.ts` builds the real
ones): one session at a time; wakes for what it listens for, the agent's
name said as a word, and the end; at most 5 wakes besides the end, the same
reason at most every 30 s; ended by `stopListening`, `until`, or the
10-minute limit; a capture that dies ends it as `failed`. A speech socket
that fails marks the result's `transcription` `failed`, and the end's wake
says so (`transcription-failed.md`) instead of "(no speech)". The agent's
process serves `/local/listening/{start,stop,now}` on its relay so a
script's `startListening` reaches the one session (`bridge.ts`).

Each session is one `listening.session` span (ended reason, audio seconds,
windows judged, transcript lines, `listening.transcription`, wakes) with a GenAI `chat` span per
window (tokens), and the gateway's own spans and usage rows bill it.
`state/run/listening/now.json` is the session listening now. The indicator
is the status line's: a session starting or ending kicks the status
publisher, whose report carries `listening_until` to the harness
(`team_agent_activity.listening_until`), and the screen viewer, the DM
header and the teammate sidebar show "Listening" until then. Nothing is
drawn on the computer's own screen: it would be in the agent's screenshots.

## Why these models

Compared for non-speech audio (music, animals, noises) in December 2026:

| Option | Quality on music/animals/noise | Latency | Cost per listened minute | Fit |
| --- | --- | --- | --- | --- |
| Gemini 4 Hydrogen, `generateContent` with inline audio (chosen) | Open-vocabulary descriptions ("a frog croaking", "slow jazz piano") and free-text `listenFor` matching in the same call | 2–4 s per window | 25 audio tokens/s at its text input rate ($1.50/M list, $0.30/M after Macro's discount): about $0.003/min list, plus a few output tokens per window | Already on the brain gateway, billed and metered; one small policy change (below) |
| Gemini Live (bidirectional audio socket) | Same family, continuous | Sub-second | Live audio input pricing, per session token counts | No Live route in the gateway; would need a new metered socket proxy like `speech_gateway.rs` |
| OpenAI Realtime (`gpt-realtime-2.1`) | Strong on speech, weaker on describing non-speech sound | Sub-second | About $32/M audio input tokens, roughly $0.02/min | No realtime route in the gateway; costlier per minute |
| YAMNet / PANNs CNN14 (AudioSet, 521–527 classes) | Fixed labels (AudioSet mAP 0.31–0.44); "Frog", "Music", "Piano" but no description and no free-text match | Real time on CPU | Free per minute, CPU on the computer | Needs ONNX runtime and weights in the image; `listenFor` limited to label lists |
| BEATs / HTS-AT | Best AudioSet mAP (about 0.48–0.50) | Heavier than CNNs on CPU | Free per minute | Same packaging cost, same fixed labels |
| CLAP (zero-shot) | Free-text labels by audio–text similarity; unreliable on open-ended tagging | Real time on CPU/GPU | Free per minute | Would give `listenFor` matching locally but still no descriptions |

Hydrogen wins on what the agent needs (a sentence it can act on, matched
against an arbitrary `listenFor`) for a fraction of a cent per minute, with
billing and admission already done. A local classifier could later gate
which windows reach the model; it isn't needed at these costs.

**Why not streaming for sounds.** The speech path is streaming. Sounds go
in overlapping windows of the one continuous capture because the gateway
has no metered streaming multimodal route: Gemini Live and OpenAI Realtime
are bidirectional sockets with their own usage events, and would need a
socket proxy in the harness like `speech_gateway.rs` (authorize, admit,
relay, meter Live's `usageMetadata` per turn, a session cap), a relay
socket route, and a session contract the gateway checks. When that exists,
`ports.sounds` becomes a stream and the windows go away; nothing else in
the session changes.

## Gateway change

`brain_gateway` refused inline audio because it could not price it.
Hydrogen bills audio input at its text input rate (Google's pricing table
lists text, image, video and audio together), so the token meter prices it
right: `BrainModel::bills_audio_as_text` lets `audio/*` inline parts through
for Hydrogen only. Neon, whose audio rate isn't established, still refuses.
