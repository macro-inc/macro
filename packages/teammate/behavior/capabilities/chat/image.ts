/**
 * Fits an attached image for the model in a dedicated child subprocess using
 * native sharp (libvips): turned upright from its EXIF orientation, no edge
 * over `longEdge` px, and re-encoded as PNG when it has transparency, JPEG
 * otherwise. A phone photo comes out well under every model's size limit.
 * The adapter behind `Shrink`.
 *
 * Running sharp in a child subprocess isolates the capability script from any
 * native or WASM decoder wedge: the parent event loop stays responsive and
 * SIGKILLs the child's process group at `shrinkTimeoutMs`, so `viewAttachment`
 * always finishes and exports its spans instead of hanging until the 10-minute
 * script timeout.
 */
import { join } from 'node:path';
import { z } from 'zod';
import { childEnvironment, nativeLibraryPath } from '../../context/children.ts';
import type { Shrink, Shrunk } from './attachment.ts';

/**
 * How long fitting one image may take before the child process group is
 * SIGKILLed and the fit fails with `ImageFitTimeoutError`.
 */
export const shrinkTimeoutMs = 30_000;

/** Past this, models scale an image down themselves: more pixels are tokens spent on nothing. */
export const longEdge = 1568;

/** Exit code the Bun worker returns when sharp falls back to `@img/sharp-wasm32`. */
export const wasmRefusedExitCode = 86;

/** The standalone worker script, beside this file. */
export const imageWorkerPath = join(import.meta.dir, 'image-worker.mjs');

export class ImageFitTimeoutError extends Error {
  readonly code = 'IMAGE_FIT_TIMEOUT';

  constructor(ms: number) {
    super(`the image took over ${ms / 1000}s to fit`);
  }
}

const WorkerHeader = z.object({
  mimeType: z.enum(['image/png', 'image/jpeg']),
  resized: z.boolean(),
});

const newlineByte = 0x0a;

const killGroup = (child: Bun.Subprocess): void => {
  try {
    process.kill(-child.pid, 'SIGKILL');
  } catch {
    // Process group already gone or unavailable; fall back to killing the child directly.
    try {
      child.kill('SIGKILL');
    } catch {
      // Already exited.
    }
  }
};

type WorkerResult = {
  readonly code: number;
  readonly stdout: Uint8Array;
  readonly stderr: string;
};

const runWorker = async (
  argv: readonly string[],
  bytes: Uint8Array,
  env: Record<string, string>,
  deadlineMs: number,
  timeoutMs: number
): Promise<WorkerResult> => {
  const remainingMs = Math.ceil(deadlineMs - performance.now());
  if (remainingMs <= 0) throw new ImageFitTimeoutError(timeoutMs);

  const child = Bun.spawn([...argv], {
    env,
    stdin: new Blob([new Uint8Array(bytes)]),
    stdout: 'pipe',
    stderr: 'pipe',
    // Own process group so SIGKILL takes any subprocesses or threads down at once.
    detached: true,
  });

  // Detached children sit in their own process group, so an outer SIGTERM or
  // exit on the capability script would not reach them without forwarding.
  const cleanup = (): void => {
    killGroup(child);
  };
  process.once('SIGTERM', cleanup);
  process.once('exit', cleanup);

  let timedOut = false;
  const timer = setTimeout(() => {
    timedOut = true;
    killGroup(child);
  }, remainingMs);

  let stdoutBuffer: ArrayBuffer;
  let stderr: string;
  let code: number;
  try {
    // Bun 1.3.13's `Response.bytes()` can resolve multi-chunk ReadableStreams
    // as a raw ArrayBuffer instead of Uint8Array; wrap `arrayBuffer()` explicitly.
    [stdoutBuffer, stderr, code] = await Promise.all([
      new Response(child.stdout).arrayBuffer(),
      new Response(child.stderr).text(),
      child.exited,
    ]);
  } finally {
    clearTimeout(timer);
    process.off('SIGTERM', cleanup);
    process.off('exit', cleanup);
  }

  if (timedOut) throw new ImageFitTimeoutError(timeoutMs);
  return { code, stdout: new Uint8Array(stdoutBuffer), stderr };
};

const parseWorkerOutput = (stdout: Uint8Array): Shrunk => {
  const split = stdout.indexOf(newlineByte);
  if (split <= 0) throw new Error('image worker returned malformed output');

  const headerText = new TextDecoder().decode(stdout.subarray(0, split));
  const header = WorkerHeader.parse(JSON.parse(headerText));
  const outBytes = stdout.subarray(split + 1);
  if (outBytes.byteLength === 0)
    throw new Error('image worker returned empty image');

  return {
    bytes: outBytes,
    mimeType: header.mimeType,
    resized: header.resized,
  };
};

export type SubprocessShrinkOptions = {
  /** Maximum time to fit one image before SIGKILLing the child. */
  readonly timeoutMs?: number;
  /** Maximum output edge in pixels. */
  readonly maxEdge?: number;
  /** Worker script path override (defaults to `imageWorkerPath`). */
  readonly workerPath?: string;
  /** Worker command override (defaults to `[process.execPath, workerPath, String(maxEdge)]`). */
  readonly command?: readonly string[];
  /** Environment to derive the child's environment from (defaults to `process.env`). */
  readonly env?: Readonly<Record<string, string | undefined>>;
  /** Override for locating Node when Bun refuses sharp's WebAssembly fallback. */
  readonly nodeBinary?: string | null;
};

/**
 * Fits an image in an isolated child subprocess with a hard parent-side
 * SIGKILL deadline. Passes `LD_LIBRARY_PATH` (from `LD_LIBRARY_PATH` or the
 * forwarded `MUPPET_NATIVE_LIBRARY_PATH`) only to this child so native
 * `@img/sharp-linux-x64` finds `libstdc++` on NixOS without exposing
 * `LD_LIBRARY_PATH` to Chromium or ffmpeg in the capability script. If Bun
 * still lacks `libstdc++` (e.g. an interactive NixOS shell) and refuses WASM
 * with exit code 86, falls back once to `node`, whose Nix binary links
 * `libstdc++` in its own RUNPATH.
 */
export const subprocessShrink = (
  options: SubprocessShrinkOptions = {}
): Shrink => {
  const timeoutMs = options.timeoutMs ?? shrinkTimeoutMs;
  const maxEdge = options.maxEdge ?? longEdge;
  const workerPath = options.workerPath ?? imageWorkerPath;

  return async (bytes) => {
    const ownEnv = options.env ?? process.env;
    const nativeLib = nativeLibraryPath(ownEnv);
    const workerEnv = childEnvironment(
      ownEnv,
      nativeLib === undefined ? {} : { LD_LIBRARY_PATH: nativeLib }
    );
    const primaryArgv = options.command ?? [
      process.execPath,
      workerPath,
      String(maxEdge),
    ];

    const deadlineMs = performance.now() + timeoutMs;
    let result = await runWorker(
      primaryArgv,
      bytes,
      workerEnv,
      deadlineMs,
      timeoutMs
    );

    // If Bun couldn't dlopen native libvips (no libstdc++ in LD_LIBRARY_PATH)
    // and refused WASM, retry once under Node within the same deadline.
    if (
      result.code === wasmRefusedExitCode &&
      (options.command === undefined || options.nodeBinary !== undefined)
    ) {
      const node =
        options.nodeBinary === undefined
          ? Bun.which('node')
          : options.nodeBinary;
      if (node !== null) {
        result = await runWorker(
          [node, workerPath, String(maxEdge)],
          bytes,
          childEnvironment(ownEnv),
          deadlineMs,
          timeoutMs
        );
      }
    }

    if (result.code !== 0) {
      const detail = result.stderr.trim();
      throw new Error(
        detail === '' ? `image worker exited with code ${result.code}` : detail
      );
    }

    return parseWorkerOutput(result.stdout);
  };
};

/** Default image fitter: native sharp in an isolated subprocess bounded by `shrinkTimeoutMs`. */
export const sharpShrink: Shrink = subprocessShrink();
