/**
 * `?preview`: answers the call service in the page, for a hand-run preview
 * with no backend (the Playwright suite scripts the network instead). The
 * settings are kept for the tab, and a join answers from them as if the
 * person joining were someone other than the owner who saved them.
 */
type Settings = { recordingEnabled: boolean; requireConsent: boolean };

const STORAGE_KEY = 'call-settings-preview';
const DEFAULTS: Settings = { recordingEnabled: true, requireConsent: false };

function readSettings(): Settings {
  try {
    const saved = sessionStorage.getItem(STORAGE_KEY);
    return saved ? { ...DEFAULTS, ...JSON.parse(saved) } : DEFAULTS;
  } catch {
    return DEFAULTS;
  }
}

function writeSettings(settings: Settings) {
  try {
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // The preview still answers; it just forgets on reload.
  }
}

const json = (body: unknown) =>
  new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });

export function answerCallServiceInPage(callId: string) {
  const fetchFromNetwork = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const request = new Request(input, init);
    const path = new URL(request.url).pathname;
    if (path.endsWith('/call/settings') && request.method === 'PUT') {
      const settings: Settings = await request.json();
      writeSettings(settings);
      return json(settings);
    }
    if (path.endsWith('/call/settings')) return json(readSettings());
    if (path.endsWith(`/call/record/${callId}/join`)) {
      const settings = readSettings();
      return json({
        started: false,
        participantId: 'macro|grace@example.com',
        shareToken: null,
        callId,
        channelId: null,
        token: 'rtc-token',
        roomName: callId,
        serverUrl: 'wss://rtc.example.com',
        recordingEnabled: settings.recordingEnabled,
        consentRequired: settings.recordingEnabled && settings.requireConsent,
      });
    }
    return fetchFromNetwork(input, init);
  };
}
