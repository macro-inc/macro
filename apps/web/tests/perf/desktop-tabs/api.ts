// A minimal client for a local stack's HTTPS proxy: passwordless login (the
// local auth build returns the code in the response) and JSON calls with a
// bearer token. The stack's certificate is the checked-in development CA.

export type Session = { email: string; userId: string; token: string };

export class Stack {
  constructor(
    readonly origin: string,
    readonly modelEmulatorUrl: string
  ) {}

  async call<T>(
    method: string,
    path: string,
    options: { token?: string; body?: unknown; timeoutMs?: number } = {}
  ): Promise<T> {
    const response = await fetch(new URL(path, this.origin), {
      method,
      headers: {
        'Content-Type': 'application/json',
        ...(options.token ? { Authorization: `Bearer ${options.token}` } : {}),
      },
      body:
        options.body === undefined ? undefined : JSON.stringify(options.body),
      tls: { rejectUnauthorized: false },
      signal: AbortSignal.timeout(options.timeoutMs ?? 60_000),
    });
    const text = await response.text();
    if (!response.ok) {
      throw new Error(
        `${method} ${path}: HTTP ${response.status} ${text.slice(0, 300)}`
      );
    }
    return JSON.parse(text || 'null') as T;
  }

  async login(email: string): Promise<Session> {
    const login = await this.call<{ code?: string }>(
      'POST',
      '/auth/login/passwordless',
      { body: { email, redirect_uri: `${this.origin}/app/` } }
    );
    if (!login.code) {
      throw new Error(
        'The stack did not return a passwordless code: is it a `just run_local` stack?'
      );
    }
    const tokens = await this.call<{ access_token: string }>(
      'GET',
      `/auth/oauth/passwordless/${encodeURIComponent(login.code)}?email=${encodeURIComponent(email)}&disable_redirect=true`
    );
    return { email, userId: `macro|${email}`, token: tokens.access_token };
  }

  async emulator(method: string, path: string, body?: unknown): Promise<void> {
    const response = await fetch(new URL(path, this.modelEmulatorUrl), {
      method,
      headers: { 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    if (!response.ok) {
      throw new Error(`emulator ${method} ${path}: HTTP ${response.status}`);
    }
  }
}
