/** Sends a keepalive request, or the same request without keepalive when the
 * browser refuses it. Once the page's pending keepalive bodies pass 64 KiB,
 * fetch rejects at once with the TypeError a network failure also gives, so
 * either is sent once more as an ordinary request. */
export async function fetchKeepaliveOrPlain(
  send: (init: RequestInit) => Promise<Response>,
  init: RequestInit
): Promise<Response> {
  if (!init.keepalive) return send(init);
  try {
    return await send(init);
  } catch (error) {
    if (!(error instanceof TypeError) || init.signal?.aborted) throw error;
    return send({ ...init, keepalive: false });
  }
}
