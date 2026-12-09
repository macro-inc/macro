import { z } from 'zod';

const insetsSchema = z.object({
  top: z.number(),
  right: z.number(),
  bottom: z.number(),
  left: z.number(),
});

/** The snapshot of the `native` source: what the app knows about its native side. */
export const nativeSnapshotSchema = z.object({
  platform: z.enum(['desktop', 'ios', 'android']),
  os: z.string(),
  /** The installed binary's build number. `null` when it did not answer in time. */
  nativeBuild: z.number().nullable(),
  /** The version of the web code that runs. */
  webVersion: z.string().nullable(),
  /** The build of the loaded web bundle. `null` in a dev build. */
  bundleBuild: z.number().nullable(),
  /** The bundle updater's status, such as `Idle` or `Downloading`. */
  bundleUpdate: z.string().nullable(),
  /** The horizontal size class that iOS reports. `null` elsewhere. */
  sizeClass: z.string().nullable(),
  mobileWidth: z.boolean(),
  touchDevice: z.boolean(),
  viewport: z.object({ width: z.number(), height: z.number() }),
  /** In CSS pixels. */
  safeArea: insetsSchema,
  online: z.boolean(),
  notificationPermission: z.string().nullable(),
});

export type NativeSnapshot = z.infer<typeof nativeSnapshotSchema>;
