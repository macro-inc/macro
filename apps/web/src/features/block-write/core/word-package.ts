import { unzipSync } from 'fflate';

/**
 * Whether a file is a Word package, the only kind the editor reads: a zip with
 * Word's parts. A legacy .doc, a PDF or a spreadsheet uploaded under a .docx
 * name is not. Reads only the zip's directory, never its contents.
 */
export function isWordPackage(bytes: Uint8Array) {
  let contentTypes = false;
  let wordPart = false;
  try {
    unzipSync(bytes, {
      filter: ({ name }) => {
        if (name === '[Content_Types].xml') contentTypes = true;
        else if (name.startsWith('word/')) wordPart = true;
        return false;
      },
    });
  } catch {
    return false;
  }
  return contentTypes && wordPart;
}
