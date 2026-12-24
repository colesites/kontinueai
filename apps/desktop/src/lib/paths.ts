// Folder paths as the system writes them: / on macOS and Linux, \ on Windows,
// where git and some agents still answer with /.

const same = (path: string) => {
  const plain = path.replace(/\\/g, "/").replace(/\/+$/, "");
  // Windows doesn't tell C:\App from c:\app.
  return /^[a-z]:/i.test(plain) || plain.startsWith("//") ? plain.toLowerCase() : plain;
};

/** The last part: a folder's or file's own name. */
export const nameOf = (path: string): string => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** Whether `path` is `folder` or somewhere inside it. */
export function isInside(path: string, folder: string): boolean {
  const [inner, outer] = [same(path), same(folder)];
  return outer !== "" && (inner === outer || inner.startsWith(`${outer}/`));
}
