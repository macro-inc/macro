/** The video file types the block opens, with the MIME type of each. */
export const SUPPORTED_VIDEO_MIMES = {
  mp4: 'video/mp4',
  mkv: 'video/x-matroska',
  webm: 'video/webm',
  avi: 'video/x-msvideo',
  mov: 'video/quicktime',
  wmv: 'video/x-ms-wmv',
  mpg: 'video/mpeg',
  mpeg: 'video/mpeg',
  m4v: 'video/mp4',
  flv: 'video/x-flv',
  f4v: 'video/mp4',
  threegp: 'video/3gpp',
} as const;

type SupportedVideoFileType = keyof typeof SUPPORTED_VIDEO_MIMES;

/** Whether the player is given a URL to play for this file type. */
export function isVideoPlaybackEnabled(
  fileType: string | null | undefined
): fileType is SupportedVideoFileType {
  return fileType != null && fileType in SUPPORTED_VIDEO_MIMES;
}
