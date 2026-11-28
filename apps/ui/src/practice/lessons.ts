// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The lessons of the practice ground as data. The files are the Rust crate's own
// (`crates/rpt-app/src/practice/lessons/*.json`, compiled into the binary); the mock reads the same
// files, so the lessons it plays cannot drift from the real ones.

import branchAndMerge from "../../../../crates/rpt-app/src/practice/lessons/branch-and-merge.json";
import firstCommit from "../../../../crates/rpt-app/src/practice/lessons/first-commit.json";
import interactiveRebase from "../../../../crates/rpt-app/src/practice/lessons/interactive-rebase.json";
import mergeConflict from "../../../../crates/rpt-app/src/practice/lessons/merge-conflict.json";
import rescueASecret from "../../../../crates/rpt-app/src/practice/lessons/rescue-a-secret.json";
import undoAnything from "../../../../crates/rpt-app/src/practice/lessons/undo-anything.json";
import type { LessonLevel } from "../commands/types";

export type Step =
  | { do: "commit"; branch: string; from?: string; message: string; files?: Record<string, string>; remove?: string[] }
  | { do: "publish"; branch: string }
  | { do: "write"; path: string; content: string };

export type Check =
  | { kind: "all" | "any"; checks: Check[] }
  | { kind: "tracked"; path: string }
  | { kind: "in_branch"; branch: string; path: string }
  | { kind: "published"; branch: string }
  | { kind: "branch_exists" | "branch_missing" | "branch_at_start"; name: string }
  | { kind: "ahead_of_start"; branch: string; base: string }
  | { kind: "merged"; branch: string; into: string }
  | { kind: "merge_in_progress" | "conflicts_resolved" | "scan_clean" }
  | { kind: "head_file"; path: string; contains?: string[]; lacks?: string[] }
  | { kind: "ahead_count"; branch: string; of: string; count: number }
  | { kind: "tree_unchanged"; branch: string }
  | { kind: "ahead_subjects_none_of"; branch: string; of: string; words: string[] }
  | { kind: "since_start_count"; branch: string; remote: string; count: number };

export interface TaskData {
  id: string;
  title: string;
  instructions: string;
  hint?: string;
  command?: string[];
  after_previous?: boolean;
  independent?: boolean;
  check: Check;
}

export interface Lesson {
  id: string;
  title: string;
  summary: string;
  level: LessonLevel;
  minutes: number;
  setup: Step[];
  tasks: TaskData[];
}

/** In the order the app offers them (`rpt_app::practice::LESSONS`). */
export const LESSONS: Lesson[] = [
  firstCommit,
  branchAndMerge,
  mergeConflict,
  interactiveRebase,
  undoAnything,
  rescueASecret,
] as Lesson[];

export function lesson(id: string): Lesson | undefined {
  return LESSONS.find((l) => l.id === id);
}
