// Resource probes: scratch fills stop at the sandbox's tmpfs, and native
// memory past the V8 heap flag stops at the sandbox's memory cgroup, which
// ends the run with the memory limit. The service and other runs go on.
export async function main(_ctx: CodeContext) {
  const out: Record<string, unknown> = {};
  try {
    const cache = await caches.open("x");
    const chunk = new Uint8Array(64 * 1024 * 1024);
    let written = 0;
    for (let n = 0; n < 16; n++) {
      await cache.put("http://x/" + n, new Response(chunk));
      written += chunk.length;
    }
    out.cacheBytesWritten = written;
  } catch (error) {
    out.cacheErr = String(error).slice(0, 200);
  }
  const buffers = [];
  for (let n = 0; n < 12; n++) {
    const buffer = new Uint8Array(256 * 1024 * 1024);
    for (let j = 0; j < buffer.length; j += 4096) buffer[j] = 1;
    buffers.push(buffer);
  }
  out.arrayBufferGiBTouched = (buffers.length * 256) / 1024;
  return { data: out };
}
