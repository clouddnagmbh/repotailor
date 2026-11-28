// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The Git extensions of waves 1 to 4, 7 and 8, one per strand, handed to the kit's views through the extension
// point (`GitHost.extensions`). Each strand owns exactly its own file here; this list is the only
// shared line and the interface commit has already put every strand in it. An extension returns
// `null` until its strand lands.

import type { GitExtension, GitHost, GitViews } from "@tailor-kit/git-ui";

import type { AppState } from "../state/app.svelte";
import { aiExtension } from "./ai";
import { backExtension } from "./back";
import { branchesExtension } from "./branches";
import { dryRunExtension } from "./dryrun";
import { gitCommandExtension } from "./gitcmd";
import { groupsExtension } from "./groups";
import { hooksExtension } from "./hooks";
import { hostsExtension } from "./hosts";
import { leaseExtension } from "./lease";
import { lfsExtension } from "./lfs";
import { lockfileExtension } from "./lockfile";
import { maintenanceExtension } from "./maintenance";
import { openExtension } from "./open";
import { paletteExtension } from "./palette";
import { parkingExtension } from "./parking";
import { practiceExtension } from "./practice";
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
import { syncActionsExtension } from "./sync-actions";
import { teamExtension } from "./team";
import { terminalExtension } from "./terminal";
import { timeMachineExtension } from "./timemachine";
import { undoExtension } from "./undo";
import { vizExtension } from "./viz";

export interface ExtensionDeps {
  app: AppState;
  views: GitViews;
  /** The window's `GitHost`, read lazily (it is built from the extensions, so it does not exist
   *  yet when they are made). Set for the wave 8 extensions (the palette lists what every
   *  extension offers, the branch switcher opens the wizards); absent in tests of one extension. */
  host?: () => GitHost;
}

export function wave1Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    sshExtension(deps),
    stagingExtension(deps),
    reposExtension(deps),
    signingExtension(deps),
    profilesExtension(deps),
    syncExtension(deps),
    // The pull request half of the former `sync` extension (wave 8, strand D owns the file).
    syncActionsExtension(deps),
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

/** Wave 4: the public launch of Free (strands A to E; F to H have no UI extension). */
export function wave4Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    gitCommandExtension(deps),
    maintenanceExtension(deps),
    practiceExtension(deps),
    teamExtension(deps),
    aiExtension(deps),
  ].filter((e): e is GitExtension => e !== null);
}

/** Wave 7: Free complete (strands A, B, D, E; C is the kit's key handling and has no extension). */
export function wave7Extensions(deps: ExtensionDeps): GitExtension[] {
  return [
    terminalExtension(deps),
    groupsExtension(deps),
    openExtension(deps),
    lockfileExtension(deps),
  ].filter((e): e is GitExtension => e !== null);
}

/** Wave 8: the new window (strands B and E; A, C, D and F work through `regions.ts` and their
 *  existing extension files: `sync.ts` and `staging.ts` (C), `sync-actions.ts` (D), `ai.ts` (F)). */
export function wave8Extensions(deps: ExtensionDeps): GitExtension[] {
  return [paletteExtension(deps), branchesExtension(deps), vizExtension(deps), backExtension(deps)].filter((e): e is GitExtension => e !== null);
}
