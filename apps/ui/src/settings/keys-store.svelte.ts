// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 7, strand C: the keyboard settings of this device ("Vim keys", off by default). A per-device
// preference of the window, not repository data, so it lives in the webview's own storage; the Git
// host reads it on every key press (`GitHost.keyboard`), so a change takes effect at once.

const KEY = "repotailor.keyboard.vim";

function read(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}

class KeyboardSettings {
  vim = $state(read());

  setVim(on: boolean): void {
    this.vim = on;
    try {
      if (on) localStorage.setItem(KEY, "1");
      else localStorage.removeItem(KEY);
    } catch {
      // Storage may be blocked; the choice then lasts until the window closes.
    }
  }
}

export const keyboardSettings = new KeyboardSettings();
