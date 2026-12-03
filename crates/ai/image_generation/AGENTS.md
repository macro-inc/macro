# image_generation

## What it is

Belongs to AI tools: generates images from a prompt (with up to three
reference images), stores them as static files, and exposes the flow through
an AI toolset (`GenerateImage`) and an HTTP route (`POST /images/generate`,
inbound layer) that the SDK's `macro.images.generate()` calls.

## Start here

- `README.md`: the request flow (reference resolution → provider → store) and
  usage-attribution rules — read this first, it's accurate and current.
- `core/src/service.rs`: `ImageGenerationService` — validates the prompt,
  resolves up to three reference images, calls the provider, saves the result.
- `core/src/ports.rs`: `ImageGenerator`, `ImageReferenceReader`, `ImageStore`
  — the three seams a host composes.
- `outbound/src/gemini.rs`: the Gemini provider adapter (records
  `usageMetadata` before decode/save so cost survives failures).
- `outbound/src/static_files.rs`: `StaticFileImageStore`.
- `inbound/src/toolset/generate_image.rs`: the AI toolset entry point.
- `inbound/src/axum_router.rs`: the HTTP adapter; hosts wrap the service in
  `AdmittedImageGenerationService` so each request is admitted against the
  acting user's AI allowance (agent turns are admitted upstream, so the tool
  path is not).

## Scope

- Owns: image generation orchestration, reference resolution, and the toolset
  wrapper.
- Not here: provider composition (which `ImageGenerator`/`ImageReferenceReader`
  to use) — that's `agent_tools`, the host crate.

## Boundaries

- Depends on: `ai_billing` (admission port), `ai_toolset`, `ai_usage`,
  `attachment`, `lexical_client`, `static_file_service_client`; with `axum`,
  `entity_registry` and `macro_authorization`.
- Used by: `agent_tools` (composes providers and wires the toolset);
  `agent_harness_service` mounts the router under `/cognition`.

## Recipes

- Add a reference source: implement `ImageReferenceReader` →
  `outbound/src/references.rs` → wire it in the composing host (`agent_tools`).
- Add a new provider: implement `ImageGenerator` → `outbound/src/<provider>.rs`
  → wire it in `agent_tools`.

## Checks

- `cargo test -p image_generation_core -p image_generation_inbound -p image_generation_outbound`.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/code.md`
  (GenAI telemetry/usage rules)
