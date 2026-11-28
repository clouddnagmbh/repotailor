// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The palette and the branch switcher are overlays of the whole window. They mount themselves
// once into the document (Svelte's `mount`), so the shell needs no line for them and nobody has
// to render a region: the shell only dispatches the key (`dispatchShortcut`).

import { mount, type Component } from "svelte";

/** Mounts `component` with `props` at the end of the document body; returns the way to remove it
 *  again. Without a document (a unit test of the logic) nothing is mounted. */
export function mountOverlay<P extends Record<string, unknown>>(component: Component<P>, props: P): () => void {
  if (typeof document === "undefined") return () => {};
  const target = document.createElement("div");
  target.dataset.overlay = "";
  document.body.append(target);
  const instance = mount(component, { target, props });
  void instance;
  return () => {
    target.remove();
  };
}
