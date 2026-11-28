// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand G: The "Lines / Structure" switch of the diff view (structure diff plugins). The
// kit's diff views offer every `fileEditors` entry of kind `diff` next to their own line view.

import type { GitExtension } from "@tailor-kit/git-ui";

import { setStructureBackend } from "../structure/holder";
import StructureDiffEditor from "../structure/StructureDiffEditor.svelte";
import type { ExtensionDeps } from "./index";

export const EXTENSION_ID = "structure";

/** Files a differ plugin could claim (the real answer is `structure.differs`, asked when the
 *  editor opens; a file no plugin claims answers with a fallback notice and the line diff). */
const STRUCTURED = /\.(json|ya?ml|xml|csv|toml|cds|properties|abap)$/i;

export function structureExtension(deps: ExtensionDeps): GitExtension | null {
  setStructureBackend(deps.app.backend);
  return {
    id: EXTENSION_ID,
    fileEditors: () => [
      {
        id: "structure",
        title: "Structure",
        kind: "diff",
        accepts: (path: string) => STRUCTURED.test(path),
        component: StructureDiffEditor,
      },
    ],
  };
}
