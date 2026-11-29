// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The `pull-rebase` action on the mock. The kit's in-memory Git has no rebase, so its plan blocks
// the action as unsupported; the core's rebase mock (`MockRebase.pull`) can do it. This routes the
// action there, the way the real core runs `GitAction::PullRebase` (plan, snapshot, undo through
// `MockUndo`, which sees the changed fields). The plan is the kit's plan for `pull` (same checks:
// a branch, an upstream, nothing in progress) with the words of a rebase.

import type { GitAction, GitActionResult, GitPlan } from "@tailor-kit/git-ui/types";

import { BackendError } from "../backend";
import type { MockRebase } from "./rebase";

interface PlanApply {
  plan(action: GitAction): Promise<GitPlan>;
  apply(action: GitAction): Promise<GitActionResult>;
}

export function withMockPullRebase<G extends PlanApply>(git: G, rebase: Pick<MockRebase, "pull">): G {
  const plan = git.plan.bind(git);
  const apply = git.apply.bind(git);
  git.plan = async (action) => {
    if (action.action !== "pull-rebase") return plan(action);
    const pull = await plan({ action: "pull" });
    if (pull.blocked) return { ...pull, action };
    const up = pull.steps[0]?.match(/from (\S+) and/)?.[1] ?? "the server";
    return {
      ...pull,
      action,
      steps: [`Gets new commits from ${up} and puts your commits on top of them; your commits get new ids.`],
      merge: undefined,
    };
  };
  git.apply = async (action) => {
    if (action.action !== "pull-rebase") return apply(action);
    const p = await git.plan(action);
    if (p.blocked) throw new BackendError("git", p.blocked.message);
    const outcome = await rebase.pull();
    return { message: outcome.result.message, reload: true };
  };
  return git;
}
