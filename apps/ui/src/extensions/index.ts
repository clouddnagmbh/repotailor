// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

// The Git extensions of waves 1 to 3, one per strand, handed to the kit's views through the extension
// point (`GitHost.extensions`). Each strand owns exactly its own file here; this list is the only
// shared line and the interface commit has already put every strand in it. An extension returns
// `null` until its strand lands.

import type { GitExtension, GitViews } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import { dryRunExtension } from "./dryrun";
import { hooksExtension } from "./hooks";
import { hostsExtension } from "./hosts";
import { leaseExtension } from "./lease";
import { lfsExtension } from "./lfs";
import { parkingExtension } from "./parking";
import { profilesExtension } from "./profiles";
import { radarExtension } from "./radar";
import { rebaseExtension } from "./rebase";
import { reposExtension } from "./repos";
import { rescueExtension } from "./rescue";
import { signingExtension } from "./signing";
import { sshExtension } from "./ssh";
import { stacksExtension } from "./stacks";
import { stagingExtension } from "./staging";
import { structureExtension } from "./structure";
import { submodulesExtension } from "./submodules";
import { syncExtension } from "./sync";
import { timeMachineExtension } from "./timemachine";
import { undoExtension } from "./undo";

export interface ExtensionDeps {
  app: AppState;
  views: GitViews;
}

export function wave1Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    sshExtension(deps),
    stagingExtension(deps),
    reposExtension(deps),
    signingExtension(deps),
    profilesExtension(deps),
    syncExtension(deps),
  ].filter((e): e is GitExtension => e !== null);
}

/** Wave 2: the safety net (strands A to F). */
export function wave2Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    timeMachineExtension(deps),
    undoExtension(deps),
    dryRunExtension(deps),
    radarExtension(deps),
    parkingExtension(deps),
    rescueExtension(deps),
  ].filter((e): e is GitExtension => e !== null);
}

/** Wave 3: the professional scope (strands A to H). */
export function wave3Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    rebaseExtension(deps),
    leaseExtension(deps),
    stacksExtension(deps),
    submodulesExtension(deps),
    lfsExtension(deps),
    hooksExtension(deps),
    structureExtension(deps),
    hostsExtension(deps),
  ].filter((e): e is GitExtension => e !== null);
}
