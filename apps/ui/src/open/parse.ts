// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The same check as `rpt_app::open::parse_link` (Rust), for the mock backend of the browser harness.
// The real app never uses this: its links are parsed in the core before they reach the window.

import { BackendError } from "../commands/backend";
import type { DeepLink } from "../commands/types";

const SCHEME = "repotailor";
const MAX_LINK = 4096;
const MAX_URL = 2048;

// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f-\u009f]/;

const hostOk = (host: string): boolean => {
  if (host.startsWith("[") && host.endsWith("]")) return /^\[[0-9a-fA-F:.]+\]$/.test(host);
  return /^[A-Za-z0-9][A-Za-z0-9.-]*$/.test(host);
};

const hostPortOk = (authority: string): boolean => {
  const i = authority.lastIndexOf(":");
  if (i > 0 && !authority.slice(i).includes("]") && authority[i - 1] !== ":") {
    return hostOk(authority.slice(0, i)) && /^[0-9]{1,5}$/.test(authority.slice(i + 1));
  }
  return hostOk(authority);
};

/** Why `url` may not fill the clone dialog, or `null`. */
export function cloneUrlProblem(url: string): string | null {
  if (url === "" || url.length > MAX_URL) return "the address is empty or too long";
  if (CONTROL.test(url) || /\s/.test(url)) return "the address contains spaces or control characters";
  const split = (rest: string): [string, string] => {
    const i = rest.indexOf("/");
    return i < 0 ? [rest, ""] : [rest.slice(0, i), rest.slice(i + 1)];
  };
  if (url.startsWith("https://")) {
    const [authority, path] = split(url.slice(8));
    if (authority.includes("@")) return "the address must not contain credentials";
    return hostPortOk(authority) && path !== "" ? null : "the address needs a host and a path";
  }
  if (url.startsWith("ssh://")) {
    const [authority, path] = split(url.slice(6));
    const at = authority.indexOf("@");
    const user = at < 0 ? null : authority.slice(0, at);
    const host = at < 0 ? authority : authority.slice(at + 1);
    if (user !== null && !/^[A-Za-z0-9._-]+$/.test(user)) return "the address must not contain credentials";
    return hostPortOk(host) && path !== "" ? null : "the address needs a host and a path";
  }
  if (url.startsWith("git@")) {
    const rest = url.slice(4);
    const i = rest.indexOf(":");
    return i > 0 && hostOk(rest.slice(0, i)) && i < rest.length - 1 ? null : "the address needs a host and a path";
  }
  return "only https://, ssh:// and git@host:path addresses are accepted";
}

const invalid = (message: string) => new BackendError("invalid", message);

function decode(text: string): string {
  if (/%(?![0-9a-fA-F]{2})/.test(text)) throw invalid("the link has a broken % escape");
  try {
    return decodeURIComponent(text);
  } catch {
    throw invalid("the link is not valid UTF-8 text");
  }
}

/** Parses `repotailor://open?path=…` and `repotailor://clone?url=…`; throws `BackendError("invalid", …)`. */
export function parseLink(link: string): DeepLink {
  if (link.length > MAX_LINK) throw invalid("the link is too long");
  if (CONTROL.test(link)) throw invalid("the link contains control characters");
  const prefix = `${SCHEME}://`;
  if (link.slice(0, prefix.length).toLowerCase() !== prefix) throw invalid(`not a ${SCHEME}:// link`);
  const rest = link.slice(prefix.length);
  if (rest.includes("#")) throw invalid("the link must not have a fragment");
  const q = rest.indexOf("?");
  const action = (q < 0 ? rest : rest.slice(0, q)).replace(/\/+$/, "").toLowerCase();
  const query = q < 0 ? "" : rest.slice(q + 1);
  if (action !== "open" && action !== "clone") throw invalid(`unknown link action "${action}" (expected open or clone)`);
  const wanted = action === "open" ? "path" : "url";
  let value: string | null = null;
  for (const pair of query.split("&").filter((p) => p !== "")) {
    const eq = pair.indexOf("=");
    const key = eq < 0 ? pair : pair.slice(0, eq);
    if (key !== wanted) throw invalid(`unknown parameter "${key}" (expected ${wanted})`);
    if (value !== null) throw invalid(`"${wanted}" is given twice`);
    value = decode(eq < 0 ? "" : pair.slice(eq + 1));
    if (CONTROL.test(value)) throw invalid("the link contains control characters");
  }
  if (!value) throw invalid(`the link needs "${wanted}"`);
  if (wanted === "path") {
    if (!/^(\/|\\\\|[A-Za-z]:[\\/])/.test(value)) throw invalid("the path must be absolute");
    return { kind: "open", path: value };
  }
  const problem = cloneUrlProblem(value);
  if (problem) throw invalid(problem);
  return { kind: "clone", url: value };
}
