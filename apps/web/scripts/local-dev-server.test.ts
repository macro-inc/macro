import { describe, expect, it } from 'vitest';
import { dropOwnOrigin, featureFlagsLine, localDevServer } from './local-dev-server';

describe('localDevServer', () => {
  it('lets browser HMR infer the page origin and leaves hosted dev unproxied', () => {
    expect(localDevServer({})).toEqual({ hmr: undefined });
  });

  it('preserves the explicit Tauri device host', () => {
    expect(localDevServer({ TAURI_DEV_HOST: '192.168.1.20' }).hmr).toEqual({
      host: '192.168.1.20',
      protocol: 'ws',
    });
  });

  it('routes HTTP and bare/query-string WebSockets without swallowing frontend paths', () => {
    const target = 'http://localhost:20109';
    const config = localDevServer({
      MACRO_LOCAL_BACKEND_PROXY: target,
      MACRO_LOCAL_HOSTNAME: 'Coworker-Dev',
      MACRO_LOCAL_BACKEND_ROUTES:
        '/auth,/connection-gateway,/websocket,/sync,/ai-editing,/i,/static-file',
    });
    const rules = Object.keys(config.proxy ?? {}).map((key) => new RegExp(key));
    for (const path of [
      '/auth/health',
      '/connection-gateway?token=test',
      '/websocket',
      '/sync/document',
      '/ai-editing/edit',
      '/i/otlp/v1/traces',
      '/static-file/file.pdf',
    ]) {
      expect(
        rules.some((rule) => rule.test(path)),
        path
      ).toBe(true);
    }
    for (const path of [
      '/app/',
      '/@vite/client',
      '/src/main.tsx',
      '/?token=hmr',
      '/authentic',
      '/sync-other',
    ]) {
      expect(
        rules.some((rule) => rule.test(path)),
        path
      ).toBe(false);
    }
    for (const options of Object.values(config.proxy ?? {})) {
      expect(options).toMatchObject({
        target,
        ws: true,
        xfwd: true,
        changeOrigin: true,
      });
    }
    expect(config.hmr).toBeUndefined();
    expect(config.allowedHosts).toEqual(['coworker-dev', '.ts.net']);
  });

  it('rejects missing or malformed routing metadata instead of proxying everything', () => {
    for (const routes of [undefined, '', '/', '/auth,', '/auth|/app']) {
      expect(() =>
        localDevServer({
          MACRO_LOCAL_BACKEND_PROXY: 'http://localhost:20109',
          MACRO_LOCAL_BACKEND_ROUTES: routes,
        })
      ).toThrow(/MACRO_LOCAL_BACKEND_ROUTES/);
    }
  });
});

describe('dropOwnOrigin', () => {
  const forwarded = (origin: string | undefined, host: string) => {
    const headers = new Map<string, string>(origin ? [['origin', origin]] : []);
    dropOwnOrigin(
      { removeHeader: (name: string) => headers.delete(name) },
      { headers: { origin, host } }
    );
    return headers.get('origin');
  };

  it("drops the page's own origin, which the stack would not know", () => {
    expect(
      forwarded('https://dev-box.tail1.ts.net:3000', 'Dev-Box.tail1.ts.net:3000')
    ).toBeUndefined();
    expect(forwarded('http://localhost:20110', 'localhost:20110')).toBeUndefined();
  });

  it("keeps another page's origin so the stack still refuses it", () => {
    for (const origin of ['https://evil.example', 'null', 'https://dev-box.tail1.ts.net:4000']) {
      expect(forwarded(origin, 'dev-box.tail1.ts.net:3000'), origin).toBe(origin);
    }
  });
});

describe('featureFlagsLine', () => {
  it("names the stack's flagPig dashboard behind its proxy, or PostHog", () => {
    expect(
      featureFlagsLine({
        VITE_FEATURE_FLAGS_SOURCE: 'flagpig',
        MACRO_LOCAL_BACKEND_PROXY: 'https://localhost:20100',
      })
    ).toBe('feature flags: https://localhost:20100/flagpig/');
    expect(featureFlagsLine({ VITE_FEATURE_FLAGS_SOURCE: 'flagpig' })).toBe(
      'feature flags: http://localhost:8486/'
    );
    expect(featureFlagsLine({ VITE_FEATURE_FLAGS_SOURCE: 'posthog' })).toBe(
      'feature flags: PostHog'
    );
    expect(featureFlagsLine({})).toBe('feature flags: PostHog');
  });
});
