# capsolver_emulator

A stand-in for CapSolver's `createTask` / `getTaskResult` API, for the agent
harness's CAPTCHA gateway (`/brain/captcha/solve`, `/brain/captcha/recognize`).
It answers scripted outcomes and never calls CapSolver. It runs in `cargo test`
(`CapsolverEmulator::start()`), as a process (`cargo run -p capsolver_emulator`,
`--listen`, default `127.0.0.1:8483`), or as a local stack's sidecar when there
is no real key (`xtask_local/src/local/capsolver_emulator.rs`).

## Checks

- `just rust-test -p capsolver_emulator`

## Behavior

- Accepts the seven token task types and three recognition types the gateway
  sends (`src/routes.rs`); any other is `ERROR_TASK_NOT_SUPPORTED`. An empty
  `clientKey` is `ERROR_KEY_DENIED_ACCESS` (401); missing required task fields
  are `ERROR_INVALID_TASK_DATA`. Errors are CapSolver's `errorId: 1` body, 400.
- A token task gets the `Outcome` scripted for its `websiteKey`, `ready` when
  none is; `rateLimited` and `zeroBalance` fail `createTask`. The token is
  `emulated-token-<taskId>`.
- A recognition gets the `RecognitionScript` set for its type, else `ready`
  with the type's default solution. `ready` answers from `createTask` itself,
  as CapSolver does.
- Control API: `PUT /_emulator/outcomes/{siteKey}`,
  `PUT /_emulator/recognitions/{taskType}` (solution in CapSolver's shape),
  `GET /_emulator/tasks` (last 500 `createTask` requests).
- `clientKey` and `proxyPassword` are never kept or returned, since a service
  may send real ones here; only `clientKeySent` / `proxyPasswordSent` are.
- Services reach it through `OVERRIDE_CAPSOLVER_API_URL`
  (`macro_service_urls::CapsolverApiUrl`). On a local stack it is
  `capsolver-emulator` on container port 8080, published on the instance's
  `CapsolverEmulator` port (8484 on the default instance).
- Not emulated: `getToken`, `getBalance`, other image tasks, Cloudflare
  Challenge.
