/** What `fixture.tsx` exposes on `window` for the tests to drive. */
type NavigationFixture = {
  tapNotification: (channelId: string) => boolean;
  openChannel: (id: string) => unknown;
  openPdf: (id: string) => unknown;
  followLink: (path: string) => unknown;
  pressed: () => string[];
};

declare global {
  interface Window {
    navigationFixture: NavigationFixture;
  }
}

export {};
