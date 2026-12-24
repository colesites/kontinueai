// Synchronous disk reads for the TypeScript worker, through the app's
// `kontinuefs` URL scheme (src-tauri/src/editor_fs.rs).

import type { DiskSource, Listing } from "./ts-disk";

export type DiskAccess = { base: string; token: string };

function request(access: DiskAccess, endpoint: string, path: string, body?: string): string | undefined {
  const url = `${access.base}/${endpoint}?t=${encodeURIComponent(access.token)}&p=${encodeURIComponent(path)}`;
  const xhr = new XMLHttpRequest();
  try {
    xhr.open(body === undefined ? "GET" : "POST", url, false);
    // Plain text keeps this a simple request, with no CORS preflight.
    if (body !== undefined) xhr.setRequestHeader("content-type", "text/plain");
    xhr.send(body);
  } catch {
    return undefined;
  }
  return xhr.status === 200 ? xhr.responseText : undefined;
}

type Raw = [string[], string[], string[]];
const toListing = ([files, dirs, links]: Raw): Listing => ({ files, dirs, links });

export function appDisk(access: DiskAccess): DiskSource {
  return {
    read: (path) => request(access, "read", path),
    list: (path) => {
      const raw = request(access, "list", path);
      return raw ? toListing(JSON.parse(raw)) : undefined;
    },
    realpath: (path) => request(access, "real", path),
    tree: (path) => {
      const raw = request(access, "tree", path);
      if (!raw) return {};
      return Object.fromEntries(Object.entries(JSON.parse(raw) as Record<string, Raw>).map(([dir, listing]) => [dir, toListing(listing)]));
    },
    bulk: (paths) => {
      const raw = request(access, "bulk", "/", JSON.stringify(paths));
      return raw ? JSON.parse(raw) : [];
    },
  };
}

export function diskWorks(access: DiskAccess): boolean {
  return request(access, "ping", "/") === "ok";
}
