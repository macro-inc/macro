/**
 * Share compiled code across file engines and raster workers. Each worker
 * still gets its own instance and memory; closing a file releases its data.
 */
import {
  wasmEngineFailed,
  wasmEngineLoading,
  wasmEngineReady,
  wasmResponseBytes,
} from '@app/lib/devtools/wasm';

let compiled: Promise<WebAssembly.Module> | undefined;

export function compiledFigModule(): Promise<WebAssembly.Module> {
  if (!compiled) compiled = compile();
  return compiled;
}

async function compile(): Promise<WebAssembly.Module> {
  const started = performance.now();
  wasmEngineLoading('fig_engine');
  try {
    const url = new URL('./wasm/fig_engine_bg.wasm', import.meta.url);
    const response = await fetch(url);
    if (!response.ok)
      throw new Error(`Unable to load design engine (${response.status})`);
    // Streaming starts compilation while the remaining bytes download.
    // Some desktop protocols do not provide the application/wasm MIME type.
    const streams =
      response.headers.get('content-type')?.split(';')[0] ===
      'application/wasm';
    const module = streams
      ? await WebAssembly.compileStreaming(response)
      : await WebAssembly.compile(await response.arrayBuffer());
    // The page compiles the module once; each worker makes its own instance.
    wasmEngineReady('fig_engine', {
      ms: performance.now() - started,
      bytes: wasmResponseBytes(response),
      thread: 'worker',
    });
    return module;
  } catch (error) {
    wasmEngineFailed('fig_engine', error);
    compiled = undefined;
    throw error;
  }
}
