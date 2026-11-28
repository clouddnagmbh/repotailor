// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Desktop shell entry: the shared UI on the TauriBackend.

import { invoke } from "@tauri-apps/api/core";
import { startApp } from "@repotailor/ui";

import { TauriBackend, type Invoke } from "./backend";

startApp(document.getElementById("app")!, new TauriBackend(invoke as Invoke));
