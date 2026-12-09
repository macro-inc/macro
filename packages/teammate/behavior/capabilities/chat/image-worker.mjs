/**
 * Standalone child process that fits one attached image with native sharp
 * (libvips): reads raw image bytes from stdin, turns it upright from EXIF,
 * fits it inside `maxEdge` px without enlarging, re-encodes as PNG if it has
 * transparency or JPEG (quality 85) otherwise, and writes a JSON header line
 * followed by the raw output bytes to stdout.
 *
 * Plain ESM JavaScript (`.mjs`) with only Node-compatible APIs so both Bun and
 * Node can execute it directly, including when resolved under `node_modules/`
 * in a deployed runtime bundle (Node 24 refuses to strip TypeScript types under
 * `node_modules/`). Under Bun, refuses sharp's WebAssembly fallback
 * (`@img/sharp-wasm32`), whose Emscripten pthreads deadlock on `Atomics.wait`
 * and freeze the main thread.
 */
import { z } from 'zod';

/** Exit code signalling that Bun loaded sharp's WebAssembly fallback instead of native libvips. */
const wasmRefusedExitCode = 86;

/** Decompression-bomb guard: refuse images with more than 40M pixels before decoding. */
const limitInputPixels = 40_000_000;

const defaultMaxEdge = 1568;

const MaxEdge = z.coerce.number().int().positive();

const readStdin = async () => {
  const chunks = [];
  for await (const chunk of process.stdin) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
  }
  return Buffer.concat(chunks);
};

const writeStdout = (chunk) =>
  new Promise((resolve, reject) => {
    process.stdout.write(chunk, (error) => {
      if (error != null) reject(error);
      else resolve();
    });
  });

const main = async () => {
  const maxEdgeArg = process.argv[2];
  const maxEdge =
    maxEdgeArg === undefined ? defaultMaxEdge : MaxEdge.parse(maxEdgeArg);

  const { default: sharp } = await import('sharp');
  if (
    typeof Bun !== 'undefined' &&
    Object.hasOwn(sharp.versions, 'emscripten')
  ) {
    process.stderr.write(
      'sharp fell back to WebAssembly under Bun; native libvips is required\n'
    );
    process.exit(wasmRefusedExitCode);
  }

  const bytes = await readStdin();
  if (bytes.byteLength === 0) throw new Error('empty image input');

  const input = sharp(bytes, {
    limitInputPixels,
    animated: false,
  });
  const { width = 0, height = 0, hasAlpha } = await input.metadata();
  const resized = Math.max(width, height) > maxEdge;
  const upright = input.rotate().resize({
    width: maxEdge,
    height: maxEdge,
    fit: 'inside',
    withoutEnlargement: true,
  });

  const mimeType = hasAlpha ? 'image/png' : 'image/jpeg';
  const out = hasAlpha
    ? await upright.png().toBuffer()
    : await upright.jpeg({ quality: 85 }).toBuffer();

  const header = Buffer.from(`${JSON.stringify({ mimeType, resized })}\n`);
  await writeStdout(header);
  await writeStdout(out);
};

try {
  await main();
} catch (error) {
  const message = error instanceof Error ? error.message : String(error);
  process.stderr.write(`${message}\n`);
  process.exit(1);
}
