# Saved call detail

Saved call recordings, transcripts, summary Markdown, and read-only discussion.
Live call UI lives in `features/channel/Call`.

## Start here

- `views/CallDetailView.tsx`: route hosts, query, header, and loading states;
  `component/CallBlockAdapter.tsx` switches desktop and touch headers.
- `component/CallRecording/CallRecordingBody.tsx`: playback, transcript,
  responsive composition, and the floating `SidePanel.Layout`.
- `core/recording-parts.ts` + `primitives/recording-timeline.ts`: playable
  parts, pause gaps, and timeline offsets.

## Boundaries

- Read records via `useCallRecordQuery` (composite recording only; historical
  camera tracks and captions are not exposed) and discussion via
  `CallDiscussionHistory`'s source slot.
- `features/block-video` mirrors this layout's cards and rows: change shared
  styling in both.
- Pass the row-owned translation through props to channel-owned saved-call bodies and timestamp controls; leave speech segments, standalone chat, and non-channel discussions unchanged.

## Gotchas

- Keep one `<video>` and one mounted transcript across the summary, transcript
  and chat tabs and across the 1108px desktop split, so playback position, idle
  controls, and transcript follow state survive.
- Play stopped and resumed `recordingParts` in that single element on one
  continuous clock from part 1, with gaps as `Recording paused` rows.
- Fullscreen the whole recording workspace (video + transcript on desktop;
  native iOS stays video-only). Phone playback controls use `FloatRegion`,
  never global dock state.
- Live `Join` stays bound to the displayed call ID; `Call again` starts a new
  session.
- Render summary Markdown unchanged (never infer sections). Keep entity-tag
  property reads inside a local `<Suspense>`.

## Checks

From `apps/web`:

- `bun run test -- src/features/block-call src/components/ui/components/ProgressPill.test.ts --maxWorkers=1`

Docs: `docs/agent-guide/calls.md`.
