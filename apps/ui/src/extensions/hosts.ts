// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Wave 3, strand H: Pull requests on Bitbucket, Azure DevOps and Gitea/Forgejo next to GitHub and
// GitLab. The pull-request actions themselves are the sync extension's (they work for every host
// `review.repo()` knows); this one makes them follow a change on the "Git hosts" page.

import type { GitExtension } from "@tailor-kit/git-ui";

import { onHostsChanged } from "../settings/hosts-changed";
import type { ExtensionDeps } from "./index";

export function hostsExtension({ app }: ExtensionDeps): GitExtension | null {
  onHostsChanged(() => void app.reload());
  return { id: "hosts" };
}
