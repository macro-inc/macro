/**
 * Whether a file is a Word package (a zip of Word parts), the only kind the
 * editor reads. A legacy .doc or a PDF uploaded under a .docx name is not.
 */
export function isWordPackage(bytes: Uint8Array) {
  return (
    bytes[0] === 0x50 &&
    bytes[1] === 0x4b &&
    bytes[2] === 0x03 &&
    bytes[3] === 0x04
  );
}
