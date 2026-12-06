// Prints one content key per wasm package, from the same function CI's wasm
// package cache uses (apps/web/scripts/wasm-cache-key.ts). Runs in the
// @wasm_keys repository rule; see wasm_keys.bzl.
//
// usage: bun wasm_keys.ts <workspace root> <{package: recipe argv} json>

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [root, commandsJson] = process.argv.slice(2);
const { wasmCacheKey } = await import(join(root, 'apps/web/scripts/wasm-cache-key.ts'));
const commands: Record<string, string[]> = JSON.parse(commandsJson);

for (const [pkg, command] of Object.entries(commands)) {
  // No CARGO_PROFILE_* overrides: the build action runs without them.
  const key: string = wasmCacheKey(root, pkg, command, {});
  writeFileSync(`${pkg}.key`, `${key}\n`);
  console.log(`${pkg} ${key}`);
}
