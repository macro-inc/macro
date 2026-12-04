# block-video

## What it is

Part of Documents: the review player video files open in, in the `video`
block and in Drive's detail pane. People comment at a moment of playback, on a
region of a paused frame, or on the video as a whole, with Macro's shared
comments.

## How it works

`VideoReview` mounts one `<video>` and reads it through a session
(`createVideoSession`): playback state, and the review state built on it
(`createVideoReview`). Comments come from an injected `VideoCommentStore`; the
app's is `useMacroComments`, which reads the document's discussion roots,
shows them with `MessageThread`, and posts through
`EntityConversationComposer` with a `video` thread anchor (`timeMs`, optional
`region`). A root with no anchor is a comment on the whole video.

## Start here

- `video-review.tsx`: the entry both hosts mount; the one desktop/touch switch.
- `primitives/create-video-review.ts`: listed threads, the open thread, the
  draft's moment and region, timeline marks, regions on the frame.
- `core/comments.ts`: ordering, timeline marks, frame and region geometry.
- `context/video-comments.ts`: the store contract; `views/macro-comments.tsx`
  and `queries/video-comments.ts` implement it for the app.
- `macro-video-review.tsx`: production wiring; `video-block.tsx` and Drive's
  `VideoDetail` pass identity and permissions to it.

## Scope

- Owns: the player, its timeline marks, the comments panel, region drawing.
- Not here: the thread and composer UI → `lib/core/messages`,
  `features/channel/Input`; the anchor's validation → `crates/comms/messages`.

## Checks

- `bun run test -- src/features/block-video`
- `bunx playwright test --config src/features/block-video/browser-test/playwright.config.ts`
  (see `browser-test/README.md`; not run in CI, run it before you push).

## Gotchas

- On touch the review pads for the pane's floating header and bottom bar
  (`--mobile-content-inset-top` and `-bottom`) and zeroes them inside, so a
  host never pads for them; the `?pane` fixture checks it.
- The look follows the saved call's recording and transcript
  (`features/block-call`): a `rounded-2xl bg-panel` player card, a
  `Layer offset={1}` `bg-surface` comments card (480px beside the player from
  1108px, stacked below that), and rows like transcript lines (`rounded-xl
  px-3 py-3`, `bg-hover` when current). Change the two together. Unlike a
  recording, the controls sit under the frame, never over it: a region can be
  drawn anywhere on a paused frame.
- Only `video-block.tsx` reads block state. Everything below takes props or
  the store, because Drive mounts the same review without a `<Block>`.
- The desktop view owns whether comments are shown and renders both toggles:
  the one in the player's controls, and the header's through the
  `headerActions` slot its host passes (`SidePanel.HeaderActions` in the app,
  ordered last so it follows Download).
- A region is stored as fractions of the frame, and `RegionLayer` covers
  exactly the drawn frame (`frameRect`), not the letterboxed stage. Position
  anything on the frame through it.
- A thread's region fades in `REGION_FADE_MS` before its moment and out as
  long after (`regionOpacity`). Which regions are on the frame changes only at
  the edges of a fade; each one's opacity is an accessor read as playback
  moves, so a box keeps its element. Below half opacity it takes no press.
- A drawn region remembers the frame it was drawn on (`DraftRegion.timeMs`);
  the comment is posted there even if playback has moved.
- Playback state is `block-call`'s `createRecordingPlayback`; it accepts only
  `RECORDING_PLAYBACK_RATES`.
- Lists render by thread id (`listedIds`), never by thread object: the store
  rebuilds every thread when any comment changes, and a card rendered by
  object would drop the reply being written in it.
- The player's keys are registered with the app's hotkey engine on the
  player's own scope (`video-stage.tsx`); a raw `keydown` handler never sees
  a key another scope has registered.
- The timeline's marks and the slider thumb share one track width; keep the
  marks' container unpadded or they drift from the thumb.

## Related

- Rules: `.agents/rules/web/architecture.md`, `.agents/rules/web/mobile.md` ·
  Docs: `docs/agent-guide/documents.md` (Videos), `docs/guides/add-block.md`
