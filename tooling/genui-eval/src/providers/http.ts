/** POST JSON with retries on rate limits and server errors. */
export async function postJson(
  url: string,
  headers: Record<string, string>,
  body: unknown,
  attempts = 5,
): Promise<{ json: Record<string, unknown>; latencyMs: number }> {
  let lastError = '';
  for (let attempt = 0; attempt < attempts; attempt++) {
    const started = performance.now();
    let response: Response;
    try {
      response = await fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json', ...headers },
        body: JSON.stringify(body),
        signal: AbortSignal.timeout(600_000),
      });
    } catch (error) {
      lastError = String(error);
      await Bun.sleep(2000 * 2 ** attempt);
      continue;
    }
    const text = await response.text();
    const latencyMs = Math.round(performance.now() - started);
    if (response.ok) return { json: JSON.parse(text), latencyMs };
    lastError = `HTTP ${response.status}: ${text.slice(0, 2000)}`;
    if (response.status !== 429 && response.status < 500) break;
    const retryAfter = Number(response.headers.get('retry-after'));
    await Bun.sleep(Number.isFinite(retryAfter) && retryAfter > 0 ? retryAfter * 1000 : 3000 * 2 ** attempt);
  }
  throw new Error(lastError);
}
