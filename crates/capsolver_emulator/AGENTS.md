# capsolver_emulator

## What it is

Test support for the agent harness's CAPTCHA gateway (`/brain/captcha/solve`
and `/brain/captcha/recognize`):
a stand-in for CapSolver's `createTask` / `getTaskResult` API that answers
scripted outcomes instead of solving anything. The gateway's CapSolver adapter
runs against it in `cargo test`, as a standalone process, or as the
`capsolver_emulator` sidecar of a local stack with no real CapSolver key
(`tooling/xtask/crates/xtask_local/src/local/capsolver_emulator.rs`).
CapSolver is never called.

## How it works

- `CapsolverEmulator::start()` listens on a `127.0.0.1` port; `cargo run -p
  capsolver_emulator` is the same emulator as a process (`--listen`, default
  `127.0.0.1:8483`).
- It accepts the seven token task types the gateway sends
  (`ReCaptchaV2[Enterprise]TaskProxyLess`, `ReCaptchaV3[Enterprise]TaskProxyLess`,
  `AntiTurnstileTaskProxyLess`, and the proxy tasks
  `ReCaptchaV2EnterpriseTask` / `ReCaptchaV3EnterpriseTask`) and the three
  recognition types (`ReCaptchaV2Classification`, `VisionEngine`,
  `ImageToTextTask`); any other is `ERROR_TASK_NOT_SUPPORTED`. An empty
  `clientKey` is `ERROR_KEY_DENIED_ACCESS` (401); a missing
  `websiteURL`/`websiteKey` on a token task, a proxy task without
  `proxyType`/`proxyAddress`/`proxyPort`/`proxyLogin`/`proxyPassword` (or one
  `proxy` string), or a recognition's missing image (`image`; `body` for
  image-to-text), `question` (tiles) or `module` (vision), is
  `ERROR_INVALID_TASK_DATA`. Requests up to 8 MiB are taken.
- A task is answered the `Outcome` scripted for its `websiteKey`, `ready`
  when none is: `ready`, `processingThenReady { polls }`, `processing`
  (forever), `unsolvable`, `timeout`, `rateLimited` and `zeroBalance` (the
  last two fail `createTask`). Errors come back as CapSolver's
  `errorId: 1` body with a 400.
- The token is `emulated-token-<taskId>`: `gRecaptchaResponse` for
  reCAPTCHA, `token` with `type: "turnstile"` for Turnstile, both with a
  `userAgent`.
- A recognition is answered the `RecognitionScript` set for its type,
  `{"outcome": "ready"}` with the type's default solution when none is:
  tiles `{"type": "multi", "objects": [0, 4, 8], "size": 3}`, vision
  `{"distance": 100}` (`{"angle": 90}` for a `rotate*` module), text
  `{"text": "emulated"}`. `ready` answers from `createTask` itself, as
  CapSolver does; `unsolvable` fails `createTask` with
  `ERROR_CAPTCHA_UNSOLVABLE`; `processing`, `processingThenReady` and
  `timeout` answer `processing` and leave the rest to `getTaskResult`.
- `/_emulator/…` is the control API: `PUT /_emulator/outcomes/{siteKey}`
  with `{"outcome": "..."}`, `PUT /_emulator/recognitions/{taskType}` with
  `{"outcome": "...", "polls"?: n, "solution"?: {...}}` (the solution in
  CapSolver's own shape, sent as given), `GET /_emulator/tasks` (the last 500
  `createTask` requests, with the task id each got, `clientKeySent` and
  `proxyPasswordSent`; the `clientKey` and `proxyPassword` themselves are
  never kept or returned, since a service may send real ones here; a
  `proxyLogin` is kept, so tests can check its session; an image over 4096
  characters is kept as `"<N base64 chars>"`).
- A service reaches it through `OVERRIDE_CAPSOLVER_API_URL`
  (`macro_service_urls::CapsolverApiUrl`). On a local stack it listens on
  container port 8080 as `capsolver-emulator`, published on the instance's
  `CapsolverEmulator` port (8484 on the default instance).

## Start here

- `src/lib.rs`: `CapsolverEmulator`, `Outcome`, `RecognitionType`,
  `RecognitionScript`, `CreatedTask`.
- `src/routes.rs`: the CapSolver routes and the control API.
- `src/test.rs`: each outcome over HTTP.

## Scope

- Owns: the two calls the harness's CapSolver adapter makes.
- Not here: `getToken`, `getBalance`, proxy tasks, other image tasks,
  Cloudflare Challenge.

## Checks

- `cargo test -p capsolver_emulator`.
