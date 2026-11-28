// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 8, strand A: the first start. One screen asks, once, for the things that are worth asking
// (who you are, whether you want AI, how dense, light or dark); "done" is remembered in this
// window's `localStorage` (a convenience, not repository state). Everything the screen lists
// besides that (recent repositories, a clone address on the clipboard) is on every empty screen.

export const FIRST_RUN_KEY = "repotailor.first-run";

export function firstRunDone(): boolean {
  try {
    return localStorage.getItem(FIRST_RUN_KEY) === "done";
  } catch {
    // Without storage the question would come back every time: do not ask.
    return true;
  }
}

export function markFirstRunDone(): void {
  try {
    localStorage.setItem(FIRST_RUN_KEY, "done");
  } catch {
    // Not remembered; the screen goes away for this window anyway.
  }
}

/** The address of a repository to clone in `text`, or `null`: `https://host/path`,
 *  `ssh://[user@]host[:port]/path` or `git@host:path`, one line, no spaces, no credentials. */
export function cloneAddress(text: string | null | undefined): string | null {
  const t = (text ?? "").trim();
  if (t === "" || /\s/.test(t) || t.length > 2048) return null;
  if (/^https:\/\/[^/@\s]+\/\S+$/i.test(t)) return t;
  if (/^ssh:\/\/(?:[^/@\s]+@)?[^/\s]+\/\S+$/i.test(t)) return t;
  if (/^[\w.-]+@[\w.-]+:[\w./~-]+$/.test(t)) return t;
  return null;
}

/** A folder from a drop: `file://` URLs (and plain absolute paths) of `text/uri-list`. */
export function droppedFolders(uriList: string): string[] {
  return uriList
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l !== "" && !l.startsWith("#"))
    .map((l) => {
      if (/^file:\/\//i.test(l)) {
        try {
          const path = decodeURIComponent(new URL(l).pathname);
          // `/C:/Users/x` on Windows.
          return /^\/[A-Za-z]:\//.test(path) ? path.slice(1) : path;
        } catch {
          return "";
        }
      }
      return /^(\/|[A-Za-z]:[\\/])/.test(l) ? l : "";
    })
    .filter((p) => p !== "");
}
