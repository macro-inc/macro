// The bundle the serving edge injects into an artifact page as runtime 2:
// installs `window.macro` once, before any page script runs.
import { installArtifactRuntime } from './artifact-runtime';

declare global {
  interface Window {
    macro?: unknown;
  }
}

if (!window.macro) {
  Object.defineProperty(window, 'macro', {
    value: installArtifactRuntime(window),
    writable: false,
    configurable: false,
  });
}
