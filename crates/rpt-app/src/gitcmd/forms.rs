// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The table of supported forms: per subcommand of [`super::SUPPORTED`] its options (each with
//! a plain-words meaning, and a reason where RepoTailor does not do it), and the translation of
//! one command's words into a [`CommandStep`].

use tk_git_types::actions::{GitAction, GitResetMode};

use super::ctx::Ctx;
use super::{CommandKind, CommandStep, CommandView, FlagNote, ParsedCommand};
use crate::workspace::CloneRequest;

/// Whether an option takes a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Val {
    No,
    /// `-m <value>`, `-m<value>`, `--message=<value>`, `--message <value>`.
    Yes,
    /// Only as `--opt=<value>` (`--force-with-lease`).
    Optional,
}

/// One option of a form.
#[derive(Debug, Clone, Copy)]
pub struct Opt {
    /// As Git spells them; the first one is the key.
    pub names: &'static [&'static str],
    pub value: Val,
    /// Plain words.
    pub meaning: &'static str,
    /// Why RepoTailor does not run a command with it (`None`: it does).
    pub refuse: Option<&'static str>,
}

const fn o(names: &'static [&'static str], value: Val, meaning: &'static str) -> Opt {
    Opt {
        names,
        value,
        meaning,
        refuse: None,
    }
}

const fn r(
    names: &'static [&'static str],
    value: Val,
    meaning: &'static str,
    why: &'static str,
) -> Opt {
    Opt {
        names,
        value,
        meaning,
        refuse: Some(why),
    }
}

use Val::{No, Optional, Yes};

const QUIET: Opt = o(
    &["-q", "--quiet"],
    No,
    "Prints less (RepoTailor prints nothing anyway).",
);
const TERMINAL: &str = "Run this in a terminal.";

const SWITCH: &[Opt] = &[
    o(
        &["-c", "--create"],
        Yes,
        "Creates a new branch with this name first, then switches to it.",
    ),
    r(
        &["-C", "--force-create"],
        Yes,
        "Creates the branch, or moves it here if it exists.",
        "Moving an existing branch this way can lose commits; delete or reset it first.",
    ),
    o(
        &["-d", "--detach"],
        No,
        "Switches to a commit without being on a branch (detached HEAD).",
    ),
    o(
        &["-t", "--track"],
        No,
        "Creates a local branch that follows the remote branch you name.",
    ),
    r(
        &["--no-track"],
        No,
        "Does not link the new branch to the one it starts from.",
        "RepoTailor links a branch started from a remote branch, as Git does by default.",
    ),
    r(
        &["-f", "--force", "--discard-changes"],
        No,
        "Throws away your local changes while switching.",
        "It throws away work without a backup; discard the changes first (git restore), then switch.",
    ),
    r(
        &["-m", "--merge"],
        No,
        "Carries local changes over by merging them.",
        "RepoTailor parks local changes instead; switch without -m.",
    ),
    r(
        &["--orphan"],
        Yes,
        "Starts a branch with no history.",
        "Branches without history are not made here.",
    ),
    QUIET,
];

const CHECKOUT: &[Opt] = &[
    o(
        &["-b"],
        Yes,
        "Creates a new branch with this name first, then switches to it.",
    ),
    r(
        &["-B"],
        Yes,
        "Creates the branch, or moves it here if it exists.",
        "Moving an existing branch this way can lose commits; delete or reset it first.",
    ),
    o(
        &["-d", "--detach"],
        No,
        "Switches to a commit without being on a branch (detached HEAD).",
    ),
    o(
        &["-t", "--track"],
        No,
        "Creates a local branch that follows the remote branch you name.",
    ),
    r(
        &["-f", "--force"],
        No,
        "Throws away your local changes while switching.",
        "It throws away work without a backup; discard the changes first (git restore), then switch.",
    ),
    r(
        &["-m", "--merge"],
        No,
        "Carries local changes over by merging them.",
        "RepoTailor parks local changes instead; switch without -m.",
    ),
    r(
        &["-p", "--patch"],
        No,
        "Picks the changes to throw away piece by piece.",
        "Use the changes view: it discards chosen lines.",
    ),
    r(
        &["--ours", "--theirs"],
        No,
        "Takes one side of a conflicted file.",
        "Use the conflict view: it takes one side with undo.",
    ),
    r(
        &["--orphan"],
        Yes,
        "Starts a branch with no history.",
        "Branches without history are not made here.",
    ),
    QUIET,
];

const BRANCH: &[Opt] = &[
    o(
        &["-d", "--delete"],
        No,
        "Deletes the branch; Git refuses when its commits are not merged.",
    ),
    o(
        &["-D"],
        No,
        "Deletes the branch even when its commits are on no other branch (a backup keeps them).",
    ),
    o(
        &["-f", "--force"],
        No,
        "With -d: deletes even an unmerged branch. With a start point: moves an existing branch there.",
    ),
    o(&["-m", "--move"], No, "Renames a branch."),
    r(
        &["-M"],
        No,
        "Renames a branch, replacing one that has the new name.",
        "Replacing a branch this way can lose commits; delete it first.",
    ),
    r(
        &["-c", "--copy", "-C"],
        No,
        "Copies a branch.",
        "Create a new branch at the same commit instead: git branch <new> <branch>.",
    ),
    o(&["-a", "--all"], No, "Lists local and remote branches."),
    o(&["-r", "--remotes"], No, "Lists the remote branches."),
    o(&["-l", "--list"], No, "Lists branches."),
    o(
        &["-v", "-vv", "--verbose"],
        No,
        "Lists branches with their last commit (and upstream).",
    ),
    o(
        &["--show-current"],
        No,
        "Prints the name of the current branch.",
    ),
    r(
        &["--merged", "--no-merged"],
        Optional,
        "Lists only branches that are (not) merged.",
        "Repository maintenance lists merged branches; open it from the repository menu.",
    ),
    r(
        &["-u", "--set-upstream-to"],
        Yes,
        "Links the branch to a remote branch.",
        "Push the branch with git push -u instead, or run this in a terminal.",
    ),
    r(
        &["--unset-upstream"],
        No,
        "Removes the branch's link to a remote branch.",
        TERMINAL,
    ),
    QUIET,
];

const MERGE: &[Opt] = &[
    o(
        &["--abort"],
        No,
        "Stops the merge in progress and goes back to where it started.",
    ),
    o(
        &["--no-edit"],
        No,
        "Takes the merge message as it is (RepoTailor never opens an editor).",
    ),
    o(
        &["--ff"],
        No,
        "Moves the branch forward when it can, otherwise makes a merge commit (the default).",
    ),
    r(
        &["--no-ff"],
        No,
        "Always makes a merge commit.",
        "RepoTailor moves the branch forward when it can; use git merge without --no-ff.",
    ),
    r(
        &["--ff-only"],
        No,
        "Only moves the branch forward; refuses otherwise.",
        "Look at the plan: it says whether the branch only moves forward. Then run git merge without --ff-only.",
    ),
    r(
        &["--squash"],
        No,
        "Takes the changes without the merge itself.",
        TERMINAL,
    ),
    r(
        &["-m"],
        Yes,
        "Sets the merge commit's message.",
        "RepoTailor writes the merge message itself; leave out -m.",
    ),
    r(
        &["--continue"],
        No,
        "Concludes the merge after the conflicts are resolved.",
        "Commit in the commit form to conclude the merge.",
    ),
    r(
        &["--no-commit"],
        No,
        "Merges but does not commit.",
        TERMINAL,
    ),
    r(
        &["-s", "--strategy", "-X", "--strategy-option"],
        Yes,
        "Chooses how Git merges.",
        "RepoTailor merges with Git's standard strategy only.",
    ),
    QUIET,
];

const PULL: &[Opt] = &[
    o(
        &["-r", "--rebase"],
        No,
        "Puts your commits on top of the fetched ones instead of merging.",
    ),
    o(
        &["--no-rebase"],
        No,
        "Merges the fetched commits into your branch.",
    ),
    o(
        &["--ff"],
        No,
        "Moves the branch forward when it can (the default).",
    ),
    r(
        &["--ff-only"],
        No,
        "Only moves the branch forward; refuses otherwise.",
        "Look at the plan first; then pull without --ff-only.",
    ),
    r(
        &["--no-ff"],
        No,
        "Always makes a merge commit.",
        "RepoTailor moves the branch forward when it can.",
    ),
    r(
        &["--autostash"],
        No,
        "Parks local changes for the pull and brings them back.",
        "Park or commit the changes first.",
    ),
    r(
        &["--tags", "--prune", "-p", "--all"],
        No,
        "Fetches more than the branch's upstream.",
        "Use git fetch for that, then git pull.",
    ),
    QUIET,
];

const PUSH: &[Opt] = &[
    o(
        &["-u", "--set-upstream"],
        No,
        "Links the branch to the remote branch, so later pushes and pulls know where to go.",
    ),
    r(
        &["-f", "--force"],
        No,
        "Replaces what is on the server, whatever it is.",
        "A force push without a lease can throw away commits others pushed. Use --force-with-lease: it only replaces what you have seen.",
    ),
    o(
        &["--force-with-lease"],
        Optional,
        "Replaces what is on the server, but only while it is still what you last fetched.",
    ),
    o(
        &["--force-if-includes"],
        No,
        "Also requires that you had integrated the remote commits locally (RepoTailor always checks this).",
    ),
    r(
        &["--tags", "--all", "--mirror"],
        No,
        "Pushes all tags or branches.",
        "Push one branch or one tag at a time.",
    ),
    r(
        &["-d", "--delete"],
        No,
        "Deletes a branch or tag on the server.",
        TERMINAL,
    ),
    r(
        &["-n", "--dry-run"],
        No,
        "Shows what would be pushed.",
        "The plan shows what is sent; run the command without --dry-run to see it.",
    ),
    r(
        &["--no-verify"],
        No,
        "Skips the pre-push hook.",
        "RepoTailor asks before skipping a hook; run the push and choose \"skip once\" there.",
    ),
    QUIET,
];

const FETCH: &[Opt] = &[
    o(&["--all"], No, "Fetches from every remote."),
    o(
        &["-p", "--prune"],
        No,
        "Removes remote branches that are gone on the server.",
    ),
    o(&["-t", "--tags"], No, "Also fetches all tags."),
    r(
        &["--depth", "--deepen", "--shallow-since"],
        Yes,
        "Fetches only part of the history.",
        "Shallow histories are not made here.",
    ),
    r(
        &["--unshallow"],
        No,
        "Fetches the rest of a shallow history.",
        TERMINAL,
    ),
    r(
        &["-n", "--dry-run"],
        No,
        "Shows what would be fetched.",
        TERMINAL,
    ),
    QUIET,
];

const REMOTE: &[Opt] = &[
    o(
        &["-v", "--verbose"],
        No,
        "Shows the address of each remote.",
    ),
    r(
        &["-f"],
        No,
        "Fetches right after adding the remote.",
        "Add it, then fetch: git fetch <name>.",
    ),
    r(
        &["-t", "-m", "--mirror"],
        Yes,
        "Sets up which branches the remote tracks.",
        TERMINAL,
    ),
    r(
        &["--push", "--add", "--delete"],
        No,
        "Changes only the push address, or adds a second one.",
        TERMINAL,
    ),
];

const STASH: &[Opt] = &[
    o(
        &["-m", "--message"],
        Yes,
        "Gives the parked changes a description.",
    ),
    o(
        &["-u", "--include-untracked"],
        No,
        "Also parks new files that are not tracked yet.",
    ),
    r(
        &["-a", "--all"],
        No,
        "Also parks ignored files.",
        "Ignored files are not parked here.",
    ),
    r(
        &["-k", "--keep-index"],
        No,
        "Leaves the staged changes in place.",
        TERMINAL,
    ),
    r(
        &["-S", "--staged"],
        No,
        "Parks only the staged changes.",
        TERMINAL,
    ),
    r(
        &["-p", "--patch"],
        No,
        "Picks the changes to park piece by piece.",
        TERMINAL,
    ),
    r(
        &["--index"],
        No,
        "Brings the staged state back too.",
        TERMINAL,
    ),
    QUIET,
];

const REVERT: &[Opt] = &[
    o(
        &["--no-edit"],
        No,
        "Takes Git's message (\"Revert …\") as it is.",
    ),
    o(
        &["--abort"],
        No,
        "Stops the revert in progress and goes back to where it started.",
    ),
    r(
        &["-e", "--edit"],
        No,
        "Opens an editor for the message.",
        "RepoTailor uses Git's message; change it afterwards with git commit --amend -m.",
    ),
    r(
        &["-n", "--no-commit"],
        No,
        "Reverts the changes but does not commit.",
        TERMINAL,
    ),
    r(
        &["-m", "--mainline"],
        Yes,
        "Reverts a merge commit against one parent.",
        TERMINAL,
    ),
    r(
        &["--continue", "--skip", "--quit"],
        No,
        "Goes on with a revert of several commits.",
        "RepoTailor reverts one commit at a time.",
    ),
];

const CHERRY_PICK: &[Opt] = &[
    o(
        &["--abort"],
        No,
        "Stops the cherry-pick in progress and goes back to where it started.",
    ),
    r(
        &["-x"],
        No,
        "Adds a line \"(cherry picked from commit …)\" to the message.",
        "RepoTailor keeps the original message; leave out -x.",
    ),
    r(
        &["-e", "--edit"],
        No,
        "Opens an editor for the message.",
        "RepoTailor keeps the original message.",
    ),
    r(
        &["-n", "--no-commit"],
        No,
        "Applies the changes but does not commit.",
        TERMINAL,
    ),
    r(
        &["-s", "--signoff"],
        No,
        "Adds a Signed-off-by line.",
        TERMINAL,
    ),
    r(
        &["-m", "--mainline"],
        Yes,
        "Picks a merge commit against one parent.",
        TERMINAL,
    ),
    r(
        &["--ff"],
        No,
        "Moves forward instead of copying when it can.",
        TERMINAL,
    ),
    r(
        &["--continue", "--skip", "--quit"],
        No,
        "Goes on with a cherry-pick of several commits.",
        "RepoTailor picks one commit at a time.",
    ),
];

const RESET: &[Opt] = &[
    o(
        &["--hard"],
        No,
        "Moves the branch and makes every tracked file match it: uncommitted changes are thrown away (a backup keeps them).",
    ),
    o(
        &["--mixed"],
        No,
        "Moves the branch; the files keep their content and show as unstaged changes (the default).",
    ),
    o(
        &["--soft"],
        No,
        "Moves the branch; the files keep their content and stay staged.",
    ),
    r(
        &["--keep"],
        No,
        "Moves the branch but keeps local changes, refusing when they are in the way.",
        "Use --mixed or --hard.",
    ),
    r(
        &["--merge"],
        No,
        "Resets while a merge is in progress.",
        "Abort the merge instead: git merge --abort.",
    ),
    r(
        &["-p", "--patch"],
        No,
        "Unstages chosen lines.",
        "Use the staging view: it unstages chosen lines.",
    ),
    QUIET,
];

const RESTORE: &[Opt] = &[
    o(
        &["-s", "--source"],
        Yes,
        "Takes the files from this commit.",
    ),
    o(
        &["-S", "--staged"],
        No,
        "Restores the staged version (unstages the changes).",
    ),
    o(
        &["-W", "--worktree"],
        No,
        "Restores the files in the working tree (the default).",
    ),
    r(
        &["-p", "--patch"],
        No,
        "Restores chosen lines.",
        "Use the changes view: it discards chosen lines.",
    ),
    r(
        &["--ours", "--theirs", "-m", "--merge"],
        No,
        "Takes one side of a conflicted file.",
        "Use the conflict view: it takes one side with undo.",
    ),
    r(
        &["--overlay"],
        No,
        "Keeps files that are missing in the source.",
        TERMINAL,
    ),
    QUIET,
];

const TAG: &[Opt] = &[
    o(
        &["-a", "--annotate"],
        No,
        "Makes an annotated tag (with a message, an author and a date).",
    ),
    o(
        &["-m", "--message"],
        Yes,
        "The tag's message (makes it annotated).",
    ),
    o(
        &["-d", "--delete"],
        No,
        "Deletes the tag here (not on the server).",
    ),
    o(&["-l", "--list"], No, "Lists tags."),
    o(&["-n"], Optional, "Lists tags with their message."),
    r(
        &["-f", "--force"],
        No,
        "Replaces a tag of the same name.",
        "Delete the tag first (git tag -d), then create it.",
    ),
    r(
        &["-s", "--sign", "-u", "--local-user"],
        No,
        "Signs the tag.",
        TERMINAL,
    ),
    r(
        &["-F", "--file"],
        Yes,
        "Reads the message from a file.",
        "Use -m with the message.",
    ),
];

const COMMIT: &[Opt] = &[
    o(
        &["-m", "--message"],
        Yes,
        "The commit message; several -m become separate paragraphs.",
    ),
    o(
        &["-a", "--all"],
        No,
        "Commits every change to tracked files, staged or not (new files stay out).",
    ),
    o(
        &["--amend"],
        No,
        "Replaces the last commit instead of making a new one (a backup keeps the old one).",
    ),
    o(
        &["--no-edit"],
        No,
        "Keeps the message as it is (with --amend).",
    ),
    o(
        &["-o", "--only"],
        No,
        "Commits only the files you name (or, with --amend and no files, only a new message).",
    ),
    o(
        &["-s", "--signoff"],
        No,
        "Adds \"Signed-off-by: your name <email>\" at the end of the message.",
    ),
    o(
        &["--fixup"],
        Yes,
        "Makes a commit \"fixup! <subject>\" that git rebase --autosquash folds into that commit.",
    ),
    o(
        &["-v", "--verbose"],
        No,
        "Shows the diff in the editor (no editor here: no effect).",
    ),
    r(
        &["--allow-empty"],
        No,
        "Commits even when nothing changed.",
        TERMINAL,
    ),
    r(
        &["--allow-empty-message"],
        No,
        "Commits without a message.",
        "Give a message with -m.",
    ),
    r(
        &["-S", "--gpg-sign", "--no-gpg-sign"],
        Optional,
        "Signs (or does not sign) the commit.",
        "RepoTailor signs as your profile says; set it in the profile.",
    ),
    r(
        &["-n", "--no-verify"],
        No,
        "Skips the pre-commit and commit-msg hooks.",
        "RepoTailor asks before skipping a hook; commit and choose \"skip once\" there.",
    ),
    r(
        &["-F", "--file"],
        Yes,
        "Reads the message from a file.",
        "Use -m with the message.",
    ),
    r(
        &["-C", "-c", "--reuse-message", "--reedit-message"],
        Yes,
        "Reuses the message of another commit.",
        "Use -m with the message.",
    ),
    r(
        &["--squash"],
        Yes,
        "Makes a commit \"squash! <subject>\".",
        "Use --fixup, or -m \"squash! <subject>\".",
    ),
    r(
        &["-i", "--include"],
        No,
        "Stages the named files, then commits everything staged.",
        "Stage them with git add, then commit.",
    ),
    r(
        &["-e", "--edit"],
        No,
        "Opens an editor for the message.",
        "Give the message with -m.",
    ),
    r(
        &["--author", "--date"],
        Yes,
        "Records another author or date.",
        "RepoTailor commits as your profile; set the identity there.",
    ),
    r(
        &["-p", "--patch"],
        No,
        "Picks the changes to commit piece by piece.",
        "Use the staging view: it stages chosen lines.",
    ),
    QUIET,
];

const REBASE: &[Opt] = &[
    o(
        &["-i", "--interactive"],
        No,
        "Opens the list of commits to reorder, edit, squash or drop them (RepoTailor's rebase editor).",
    ),
    o(
        &["--onto"],
        Yes,
        "Puts the commits on top of this commit instead of on top of the upstream.",
    ),
    o(
        &["--autosquash"],
        No,
        "Moves fixup!, squash! and amend! commits next to the commit they fix and folds them in.",
    ),
    o(
        &["--no-autosquash"],
        No,
        "Leaves fixup! and squash! commits where they are (the default).",
    ),
    o(
        &["--continue"],
        No,
        "Goes on with the rebase after the conflicts are resolved.",
    ),
    o(
        &["--skip"],
        No,
        "Leaves out the commit that stopped and goes on.",
    ),
    o(
        &["--abort"],
        No,
        "Stops the rebase and goes back to where it started.",
    ),
    o(
        &["-m", "--merge"],
        No,
        "Replays the commits with merges (how RepoTailor always does it).",
    ),
    r(
        &["--root"],
        No,
        "Rebases every commit down to the first one.",
        TERMINAL,
    ),
    r(
        &["-r", "--rebase-merges"],
        Optional,
        "Keeps merge commits in the rebased history.",
        TERMINAL,
    ),
    r(
        &["-x", "--exec"],
        Yes,
        "Runs a command after each commit.",
        "RepoTailor runs no commands in a rebase; run this in a terminal.",
    ),
    r(
        &["--keep-base"],
        No,
        "Keeps the commits on their base.",
        TERMINAL,
    ),
    r(
        &["--autostash"],
        No,
        "Parks local changes for the rebase.",
        "Park or commit the changes first.",
    ),
    r(&["--no-verify"], No, "Skips the pre-rebase hook.", TERMINAL),
    r(
        &["-f", "--force-rebase", "--no-ff"],
        No,
        "Rewrites even the commits that would not change.",
        TERMINAL,
    ),
    r(
        &["--quit", "--edit-todo"],
        No,
        "Changes the rebase in progress.",
        "Use the rebase view: continue, skip or abort.",
    ),
    QUIET,
];

const ADD: &[Opt] = &[
    o(
        &["-A", "--all"],
        No,
        "Stages every change: new, changed and deleted files.",
    ),
    o(
        &["-u", "--update"],
        No,
        "Stages changed and deleted tracked files; new files stay out.",
    ),
    o(&["-v", "--verbose"], No, "Prints the staged files."),
    r(
        &["-f", "--force"],
        No,
        "Also stages ignored files.",
        TERMINAL,
    ),
    r(
        &["-p", "--patch", "-i", "--interactive"],
        No,
        "Picks the changes to stage piece by piece.",
        "Use the staging view: it stages chosen lines.",
    ),
    r(
        &["-N", "--intent-to-add"],
        No,
        "Records that a new file will be added later.",
        TERMINAL,
    ),
    r(
        &["-n", "--dry-run"],
        No,
        "Shows what would be staged.",
        "The changes view shows what is staged.",
    ),
    r(
        &["--chmod"],
        Yes,
        "Changes the executable bit in the index.",
        TERMINAL,
    ),
];

const RM: &[Opt] = &[
    o(
        &["--cached"],
        No,
        "Removes the files from the index only: they stay on disk and become untracked.",
    ),
    o(&["-r"], No, "Also works on folders (every file in them)."),
    r(
        &["-f", "--force"],
        No,
        "Removes even files with changes.",
        TERMINAL,
    ),
    r(
        &["-n", "--dry-run"],
        No,
        "Shows what would be removed.",
        TERMINAL,
    ),
    QUIET,
];

const CLONE: &[Opt] = &[
    o(
        &["-b", "--branch"],
        Yes,
        "Checks out this branch instead of the remote's default.",
    ),
    r(
        &["--depth", "--shallow-since", "--single-branch"],
        Yes,
        "Fetches only part of the history.",
        "Shallow clones are not made here.",
    ),
    r(
        &["--bare", "--mirror"],
        No,
        "Makes a repository without working tree.",
        TERMINAL,
    ),
    r(
        &["--recurse-submodules", "--recursive"],
        No,
        "Also clones the submodules.",
        "Clone, then initialize the submodules in the side bar.",
    ),
    r(
        &["-o", "--origin"],
        Yes,
        "Names the remote other than origin.",
        TERMINAL,
    ),
    QUIET,
];

const LOG: &[Opt] = &[
    o(&["--oneline"], No, "One line per commit."),
    o(&["--graph"], No, "Draws the branches next to the commits."),
    o(
        &["--all"],
        No,
        "Shows every branch, not only the current one.",
    ),
    o(
        &["--decorate"],
        No,
        "Shows branch and tag names next to the commits.",
    ),
    o(
        &["-n", "--max-count"],
        Yes,
        "Shows at most this many commits.",
    ),
    o(&["--stat"], No, "Lists the changed files of each commit."),
    o(&["-p", "--patch"], No, "Shows each commit's changes."),
    o(&["--reverse"], No, "Oldest first."),
    o(
        &["--author"],
        Yes,
        "Only commits by this author (the graph's search finds them).",
    ),
    o(
        &["--since", "--after", "--until", "--before"],
        Yes,
        "Only commits from this time (the graph shows them by date).",
    ),
    o(&["--pretty", "--format"], Yes, "Formats each commit."),
    o(&["--abbrev-commit"], No, "Short commit ids."),
    o(
        &["--first-parent"],
        No,
        "Follows only the first parent of merges.",
    ),
    o(&["--no-merges"], No, "Leaves out merge commits."),
];

const STATUS: &[Opt] = &[
    o(&["-s", "--short"], No, "A short list."),
    o(
        &["-b", "--branch"],
        No,
        "Also shows the branch and how far it is ahead or behind.",
    ),
    o(&["--porcelain"], Optional, "A list for programs."),
    o(
        &["-u", "--untracked-files"],
        Optional,
        "Shows new files that are not tracked yet.",
    ),
    o(&["-v", "--verbose"], No, "Also shows the changes."),
];

const DIFF: &[Opt] = &[
    o(&["--staged", "--cached"], No, "Shows the staged changes."),
    o(&["--stat"], No, "Lists the changed files with counts."),
    o(
        &["--name-only", "--name-status"],
        No,
        "Lists only the changed files.",
    ),
    o(
        &["-w", "--ignore-all-space"],
        No,
        "Ignores changes in spaces.",
    ),
    o(
        &["--word-diff"],
        Optional,
        "Shows changed words instead of lines.",
    ),
    o(&["--color", "--no-color"], Optional, "Colors the output."),
];

const SHOW: &[Opt] = &[
    o(&["--stat"], No, "Lists the changed files with counts."),
    o(
        &["--name-only", "--name-status"],
        No,
        "Lists only the changed files.",
    ),
    o(&["--oneline"], No, "The commit on one line."),
    o(
        &["-s", "--no-patch"],
        No,
        "Only the commit, without its changes.",
    ),
    o(&["--pretty", "--format"], Yes, "Formats the commit."),
];

const BLAME: &[Opt] = &[
    o(&["-w"], No, "Ignores changes in spaces."),
    o(&["-e", "--show-email"], No, "Shows email addresses."),
    r(
        &["-L"],
        Yes,
        "Only these lines.",
        "The blame view shows the whole file; scroll to the lines.",
    ),
    r(
        &["-C", "-M"],
        Optional,
        "Follows lines moved from other files.",
        TERMINAL,
    ),
];

/// The options of `sub` (empty for a subcommand that is not supported).
pub fn options(sub: &str) -> &'static [Opt] {
    match sub {
        "switch" => SWITCH,
        "checkout" => CHECKOUT,
        "branch" => BRANCH,
        "merge" => MERGE,
        "pull" => PULL,
        "push" => PUSH,
        "fetch" => FETCH,
        "remote" => REMOTE,
        "stash" => STASH,
        "revert" => REVERT,
        "cherry-pick" => CHERRY_PICK,
        "reset" => RESET,
        "restore" => RESTORE,
        "tag" => TAG,
        "commit" => COMMIT,
        "rebase" => REBASE,
        "add" => ADD,
        "rm" => RM,
        "clone" => CLONE,
        "log" => LOG,
        "status" => STATUS,
        "diff" => DIFF,
        "show" => SHOW,
        "blame" => BLAME,
        _ => &[],
    }
}

// ---- options ---------------------------------------------------------------------------------

struct Given {
    key: &'static str,
    written: String,
    value: Option<String>,
    meaning: &'static str,
}

/// The options and words of one command.
struct Args {
    given: Vec<Given>,
    pos: Vec<String>,
    /// The words after `--` (`None`: there was no `--`).
    after: Option<Vec<String>>,
}

impl Args {
    fn has(&self, key: &str) -> bool {
        self.given.iter().any(|g| g.key == key)
    }

    fn value(&self, key: &str) -> Option<&str> {
        self.given
            .iter()
            .rev()
            .find(|g| g.key == key)
            .and_then(|g| g.value.as_deref())
    }

    fn values(&self, key: &str) -> Vec<&str> {
        self.given
            .iter()
            .filter(|g| g.key == key)
            .filter_map(|g| g.value.as_deref())
            .collect()
    }

    /// Each option given, explained (once per spelling).
    fn notes(&self) -> Vec<FlagNote> {
        let mut out: Vec<FlagNote> = Vec::new();
        for g in &self.given {
            if out.iter().any(|n| n.flag == g.written) {
                continue;
            }
            out.push(FlagNote {
                flag: g.written.clone(),
                meaning: g.meaning.to_owned(),
            });
        }
        out
    }
}

fn find(opts: &'static [Opt], name: &str) -> Option<&'static Opt> {
    opts.iter().find(|o| o.names.contains(&name))
}

fn unknown(sub: &str, flag: &str) -> String {
    format!("RepoTailor does not know the option {flag} of git {sub}. Run this in a terminal.")
}

fn refused(flag: &str, o: &Opt) -> String {
    format!("{flag}: {} {}", o.meaning, o.refuse.unwrap_or(TERMINAL))
}

/// Splits the words after the subcommand into options and the rest (like Git's own parser:
/// `--name=value`, `--name value`, `-xvalue`, `-x value`, bundled short options, `--`).
fn args(sub: &str, words: &[String]) -> Result<Args, String> {
    let opts = options(sub);
    let mut a = Args {
        given: Vec::new(),
        pos: Vec::new(),
        after: None,
    };
    let mut i = 0;
    let push = |a: &mut Args,
                o: &'static Opt,
                written: String,
                value: Option<String>|
     -> Result<(), String> {
        if o.refuse.is_some() {
            return Err(refused(&written, o));
        }
        a.given.push(Given {
            key: o.names[0],
            written,
            value,
            meaning: o.meaning,
        });
        Ok(())
    };
    while i < words.len() {
        let w = &words[i];
        i += 1;
        if w == "--" {
            a.after = Some(words[i..].to_vec());
            break;
        }
        if let Some(long) = w.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (format!("--{n}"), Some(v.to_owned())),
                None => (w.clone(), None),
            };
            let o = find(opts, &name).ok_or_else(|| unknown(sub, &name))?;
            let value = match (o.value, inline) {
                (No, Some(_)) => {
                    return Err(format!("{name} takes no value. Run this in a terminal."));
                }
                (No, None) | (Optional, None) => None,
                (_, Some(v)) => Some(v),
                (Yes, None) => {
                    let v = words
                        .get(i)
                        .ok_or_else(|| format!("{name} needs a value."))?;
                    i += 1;
                    Some(v.clone())
                }
            };
            push(&mut a, o, name, value)?;
            continue;
        }
        if w.len() > 1 && w.starts_with('-') {
            // `git log -5`: at most five commits.
            if sub == "log" && w[1..].chars().all(|c| c.is_ascii_digit()) {
                let o = find(opts, "-n").expect("log has -n");
                push(&mut a, o, w.clone(), Some(w[1..].to_owned()))?;
                continue;
            }
            // Spelled as one word (`-vv`).
            if let Some(o) = find(opts, w)
                && o.value == No
            {
                push(&mut a, o, w.clone(), None)?;
                continue;
            }
            let chars: Vec<char> = w[1..].chars().collect();
            let mut k = 0;
            while k < chars.len() {
                let flag = format!("-{}", chars[k]);
                k += 1;
                let o = find(opts, &flag).ok_or_else(|| unknown(sub, &flag))?;
                match o.value {
                    No | Optional => push(&mut a, o, flag, None)?,
                    Yes => {
                        let rest: String = chars[k..].iter().collect();
                        let v = if rest.is_empty() {
                            let v = words
                                .get(i)
                                .ok_or_else(|| format!("{flag} needs a value."))?;
                            i += 1;
                            v.clone()
                        } else {
                            rest
                        };
                        push(&mut a, o, flag, Some(v))?;
                        break;
                    }
                }
            }
            continue;
        }
        a.pos.push(w.clone());
    }
    Ok(a)
}

// ---- paths -----------------------------------------------------------------------------------

/// A path as the user wrote it (relative to the repository root, where RepoTailor runs the
/// command) → repository-relative with a leading `/`; `.` is the root.
fn repo_path(ctx: &Ctx, path: &str) -> Result<String, String> {
    if path.contains(['*', '?', '[']) || path.starts_with(':') {
        return Err(format!(
            "\"{path}\" is a pattern (pathspec); RepoTailor works on named files and folders. Name them, or run this in a terminal."
        ));
    }
    let mut rel = path.replace('\\', "/");
    if rel.starts_with('/') {
        let Some(root) = ctx.worktree() else {
            return Err(format!(
                "\"{path}\" is an absolute path; open the repository first."
            ));
        };
        let root = root.to_string_lossy().replace('\\', "/");
        match rel.strip_prefix(root.trim_end_matches('/')) {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => rel = rest.to_owned(),
            _ => return Err(format!("\"{path}\" is outside the repository.")),
        }
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("\"{path}\" is outside the repository."));
                }
            }
            p => parts.push(p),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

fn repo_paths(ctx: &Ctx, paths: &[String]) -> Result<Vec<String>, String> {
    paths.iter().map(|p| repo_path(ctx, p)).collect()
}

fn shown(paths: &[String]) -> String {
    match paths {
        [one] if one == "/" => "every file".to_owned(),
        [one] => one.trim_start_matches('/').to_owned(),
        many => format!("{} paths", many.len()),
    }
}

// ---- the translation -------------------------------------------------------------------------

/// What one form becomes.
/// How RepoTailor's stash entries differ from Git's (the files are the same).
const STASH_RECORD: &str = "The stash entry holds the same changes and the files are the same, but RepoTailor writes its own stash commits (message \"On <branch>: Parked on <branch>\" instead of \"WIP on <branch>: …\", and its own record of the index), so their ids differ from Git's.";

/// The difference of a switch with parking on.
const PARKS: &str = "RepoTailor parks your uncommitted changes on the branch you leave and brings back what was parked on the new one (Settings \u{2192} Parking turns this off); Git carries uncommitted changes over to the other branch.";

struct Out {
    kind: CommandKind,
    step: CommandStep,
    summary: String,
    difference: Option<String>,
}

impl Out {
    fn write(step: CommandStep, summary: impl Into<String>) -> Self {
        Self {
            kind: CommandKind::Write,
            step,
            summary: summary.into(),
            difference: None,
        }
    }
    fn action(action: GitAction, summary: impl Into<String>) -> Self {
        Self::write(CommandStep::Action { action }, summary)
    }
    fn view(view: CommandView, summary: impl Into<String>) -> Self {
        Self {
            kind: CommandKind::Read,
            step: CommandStep::View { view },
            summary: summary.into(),
            difference: None,
        }
    }
    fn differs(mut self, how: impl Into<String>) -> Self {
        self.difference = Some(how.into());
        self
    }
}

type Res = Result<Out, String>;

fn at_most(a: &Args, n: usize, what: &str) -> Result<(), String> {
    if a.pos.len() > n {
        return Err(format!(
            "Too many words for {what}: \"{}\". RepoTailor runs one {what} at a time.",
            a.pos[n..].join(" ")
        ));
    }
    Ok(())
}

fn need_repo(what: &str) -> String {
    format!("{what} needs the open repository to know; open it first.")
}

/// The words of `git <sub> …` (without `git`) become the step for it.
fn translate(sub: &str, rest: &[String], ctx: &Ctx) -> Result<(Out, Vec<FlagNote>), String> {
    // `git stash` and `git remote` have subcommands of their own, before the options.
    let (verb, words): (Option<&str>, &[String]) = match sub {
        "stash" | "remote" => match rest.first() {
            Some(w) if !w.starts_with('-') => (Some(w.as_str()), &rest[1..]),
            _ => (None, rest),
        },
        _ => (None, rest),
    };
    let a = args(sub, words)?;
    let out = match sub {
        "switch" => switch(&a, ctx)?,
        "checkout" => checkout(&a, ctx)?,
        "branch" => branch(&a, ctx)?,
        "merge" => merge(&a)?,
        "pull" => pull(&a, ctx)?,
        "push" => push(&a, ctx)?,
        "fetch" => fetch(&a)?,
        "remote" => remote(verb, &a)?,
        "stash" => stash(verb, &a, ctx)?,
        "revert" => pick(&a, "revert")?,
        "cherry-pick" => pick(&a, "cherry-pick")?,
        "reset" => reset(&a, ctx)?,
        "restore" => restore(&a, ctx)?,
        "tag" => tag(&a)?,
        "commit" => commit(&a, ctx)?,
        "rebase" => rebase(&a, ctx)?,
        "add" => add(&a, ctx)?,
        "rm" => rm(&a, ctx)?,
        "clone" => clone(&a)?,
        "log" => log(&a)?,
        "status" => {
            at_most(&a, 0, "status")?;
            Out::view(
                CommandView::Changes,
                "Shows what changed: the changes view.",
            )
        }
        "diff" => diff(&a, ctx)?,
        "show" => show(&a)?,
        "blame" => blame(&a, ctx)?,
        _ => return Err(format!("git {sub} is not supported. {TERMINAL}")),
    };
    Ok((out, a.notes()))
}

/// What `git switch <name>` switches to: a local branch, or Git's guess, the one remote branch
/// of that name (a local branch that follows it is created).
fn switch_target(name: &str, ctx: &Ctx) -> Result<(String, String), String> {
    match ctx.is_local(name) {
        None | Some(true) => Ok((
            name.to_owned(),
            format!("Switches to the branch {name}; your files show its state."),
        )),
        Some(false) => match ctx.remotes_with(name).as_slice() {
            [one] => Ok((
                one.clone(),
                format!("Creates the branch {name} from {one}, linked to it, and switches to it."),
            )),
            [] => Err(format!(
                "There is no branch \"{name}\". To look at a commit or tag without a branch, add --detach."
            )),
            many => Err(format!(
                "\"{name}\" is on several remotes ({}): name one, e.g. git switch --track {}.",
                many.join(", "),
                many[0]
            )),
        },
    }
}

/// A commit to look at without a branch: names of branches are turned into their commit, since
/// RepoTailor's switch to a branch name goes onto the branch.
fn detach_target(rev: &str, ctx: &Ctx) -> String {
    let named = ctx.is_local(rev) == Some(true) || ctx.is_remote_branch(rev) == Some(true);
    if named && let Some(id) = ctx.tip(rev) {
        return id;
    }
    rev.to_owned()
}

fn previous(ctx: &Ctx) -> Result<String, String> {
    if !ctx.known() {
        return Err(need_repo("The previous branch (-)"));
    }
    ctx.previous_branch()
        .ok_or_else(|| "There is no previous branch to go back to.".to_owned())
}

fn create_branch(name: &str, start: Option<&str>, switch: bool, ctx: &Ctx) -> Out {
    let start_s = start.unwrap_or("HEAD").to_owned();
    let from = if start_s == "HEAD" {
        "here".to_owned()
    } else {
        format!("from {start_s}")
    };
    let summary = if switch {
        format!("Creates the branch {name} {from} and switches to it.")
    } else {
        format!("Creates the branch {name} {from} (you stay where you are).")
    };
    let out = Out::action(
        GitAction::CreateBranch {
            name: name.to_owned(),
            start: start_s.clone(),
            switch,
        },
        summary,
    );
    if ctx.is_remote_branch(&start_s) == Some(true) {
        return out.differs(format!(
            "Git also links {name} to {start_s} (its upstream); RepoTailor does not: push it with git push -u to link it."
        ));
    }
    out
}

fn switch(a: &Args, ctx: &Ctx) -> Res {
    if let Some(name) = a.value("-c") {
        at_most(a, 1, "branch start")?;
        return Ok(create_branch(
            name,
            a.pos.first().map(String::as_str),
            true,
            ctx,
        ));
    }
    at_most(a, 1, "switch")?;
    let target = a.pos.first().map(String::as_str);
    if a.has("-d") {
        let rev = target.unwrap_or("HEAD");
        return Ok(Out::action(
            GitAction::Switch {
                target: detach_target(rev, ctx),
            },
            format!("Shows the files of {rev} without being on a branch (detached HEAD)."),
        ));
    }
    let Some(target) = target else {
        return Err("Name the branch to switch to.".into());
    };
    if target == "-" {
        let prev = previous(ctx)?;
        return Ok(Out::action(
            GitAction::Switch {
                target: prev.clone(),
            },
            format!("Switches back to {prev}, the branch you were on before."),
        ));
    }
    if a.has("-t") {
        return track(target, ctx);
    }
    if ctx.is_local(target) == Some(false)
        && (ctx.is_remote_branch(target) == Some(true) || ctx.is_tag(target) == Some(true))
    {
        return Err(format!(
            "{target} is not a local branch: git switch needs a branch. Add --detach to look at it, or --track to make a branch that follows it."
        ));
    }
    let (t, summary) = switch_target(target, ctx)?;
    Ok(Out::action(GitAction::Switch { target: t }, summary))
}

fn track(remote_branch: &str, ctx: &Ctx) -> Res {
    let Some((_, name)) = remote_branch.split_once('/') else {
        return Err(format!(
            "--track needs a remote branch such as origin/{remote_branch}."
        ));
    };
    if ctx.is_local(name) == Some(true) {
        return Err(format!("A branch named {name} exists already."));
    }
    Ok(Out::action(
        GitAction::Switch {
            target: remote_branch.to_owned(),
        },
        format!(
            "Creates the branch {name} from {remote_branch}, linked to it, and switches to it."
        ),
    ))
}

fn checkout(a: &Args, ctx: &Ctx) -> Res {
    if let Some(name) = a.value("-b") {
        at_most(a, 1, "branch start")?;
        return Ok(create_branch(
            name,
            a.pos.first().map(String::as_str),
            true,
            ctx,
        ));
    }
    // `git checkout [<rev>] -- <paths>`, and `git checkout <file>` when it is no ref but a file.
    let paths: Option<(Option<&str>, Vec<String>)> = match &a.after {
        Some(after) => {
            at_most(a, 1, "source")?;
            Some((a.pos.first().map(String::as_str), after.clone()))
        }
        None => match a.pos.as_slice() {
            [one]
                if !a.has("-d")
                    && one != "-"
                    && ctx.resolve(one).is_none()
                    && ctx.exists(&repo_path(ctx, one).unwrap_or_default()) == Some(true) =>
            {
                Some((None, vec![one.clone()]))
            }
            _ => None,
        },
    };
    if let Some((rev, paths)) = paths {
        if paths.is_empty() {
            return Err("Name the files after --.".into());
        }
        let paths = repo_paths(ctx, &paths)?;
        return Ok(match rev {
            Some(rev) => Out::action(
                GitAction::RestoreFiles {
                    rev: rev.to_owned(),
                    paths: paths.clone(),
                },
                format!(
                    "Makes the working files {} what {rev} has (a backup keeps them as they are).",
                    shown(&paths)
                ),
            )
            .differs(restore_stages(rev)),
            None => discard(paths, ctx),
        });
    }
    at_most(a, 1, "checkout")?;
    let Some(target) = a.pos.first().map(String::as_str) else {
        return Err("Name the branch, tag or commit to check out.".into());
    };
    if target == "-" {
        let prev = previous(ctx)?;
        return Ok(Out::action(
            GitAction::Switch {
                target: prev.clone(),
            },
            format!("Switches back to {prev}, the branch you were on before."),
        ));
    }
    if a.has("-t") {
        return track(target, ctx);
    }
    if a.has("-d")
        || ctx.is_remote_branch(target) == Some(true) && ctx.is_local(target) == Some(false)
    {
        return Ok(Out::action(
            GitAction::Switch {
                target: detach_target(target, ctx),
            },
            format!("Shows the files of {target} without being on a branch (detached HEAD)."),
        ));
    }
    if ctx.is_local(target) == Some(false) && ctx.remotes_with(target).is_empty() {
        // A tag or a commit: detached, as Git does.
        return Ok(Out::action(
            GitAction::Switch {
                target: target.to_owned(),
            },
            format!("Shows the files of {target} without being on a branch (detached HEAD)."),
        ));
    }
    let (t, summary) = switch_target(target, ctx)?;
    Ok(Out::action(GitAction::Switch { target: t }, summary))
}

/// `git restore <paths>` / `git checkout -- <paths>`: the working files from the index.
fn discard(paths: Vec<String>, ctx: &Ctx) -> Out {
    let all = paths.iter().any(|p| p == "/");
    let out = Out::action(
        GitAction::Discard {
            paths: if all { Vec::new() } else { paths.clone() },
        },
        format!(
            "Throws away the uncommitted changes of {} (a backup keeps them).",
            shown(&paths)
        ),
    );
    let staged = ctx.files().map(|fs| {
        fs.iter()
            .any(|f| f.staged.is_some() && paths.iter().any(|p| under(&f.path, p)))
    });
    if staged != Some(false) {
        return out.differs(
            "Git takes the files from the index, so staged changes stay; RepoTailor takes them from the last commit and unstages them too.",
        );
    }
    out
}

/// `path` is `dir` or inside it (both repository-relative with `/`).
pub(crate) fn under(path: &str, dir: &str) -> bool {
    dir == "/" || path == dir || path.starts_with(&format!("{}/", dir.trim_end_matches('/')))
}

fn branch(a: &Args, ctx: &Ctx) -> Res {
    let force = a.has("-D") || a.has("-f");
    if a.has("-d") || a.has("-D") {
        at_most(a, 1, "branch deletion")?;
        let Some(name) = a.pos.first() else {
            return Err("Name the branch to delete.".into());
        };
        let summary = if force {
            format!(
                "Deletes the branch {name}, also when its commits are on no other branch (a backup keeps them)."
            )
        } else {
            format!("Deletes the branch {name}.")
        };
        let out = Out::action(
            GitAction::DeleteBranch {
                name: name.clone(),
                force,
            },
            summary,
        );
        return Ok(if force {
            out
        } else {
            out.differs("Git refuses when the branch is not merged into its upstream or the current branch; RepoTailor refuses only when its commits are on no other branch.")
        });
    }
    if a.has("-m") {
        at_most(a, 2, "rename")?;
        let (from, to) = match a.pos.as_slice() {
            [to] => (
                ctx.current()
                    .ok_or_else(|| need_repo("The current branch"))?,
                to.clone(),
            ),
            [from, to] => (from.clone(), to.clone()),
            _ => return Err("Name the new name of the branch.".into()),
        };
        return Ok(Out::action(
            GitAction::RenameBranch {
                from: from.clone(),
                to: to.clone(),
            },
            format!("Renames the branch {from} to {to}."),
        ));
    }
    let listing =
        a.has("-a") || a.has("-r") || a.has("-l") || a.has("-v") || a.has("--show-current");
    if a.pos.is_empty() || listing {
        return Ok(Out::view(
            CommandView::Graph { rev: None },
            "Lists the branches: the side bar shows them, with the graph.",
        ));
    }
    at_most(a, 2, "branch")?;
    let name = &a.pos[0];
    let start = a.pos.get(1).map(String::as_str);
    if a.has("-f") {
        let target = start.unwrap_or("HEAD").to_owned();
        if ctx.current().as_deref() == Some(name.as_str()) {
            return Err(format!(
                "{name} is the current branch: move it with git reset instead."
            ));
        }
        return Ok(Out::action(
            GitAction::RestoreBranch {
                name: name.clone(),
                target: target.clone(),
            },
            format!("Points the branch {name} at {target} (a backup keeps where it was)."),
        ));
    }
    Ok(create_branch(name, start, false, ctx))
}

const MERGE_MESSAGE: &str = "When Git makes a merge commit, its message reads \"Merge branch '<name>'\"; RepoTailor's reads \"Merge <name> into <branch>\". In a conflict RepoTailor's markers name the branch (<<<<<<< main) where Git's say <<<<<<< HEAD. Refs (apart from that commit's id), index and files are the same.";

fn merge(a: &Args) -> Res {
    if a.has("--abort") {
        at_most(a, 0, "abort")?;
        return Ok(Out::action(
            GitAction::Abort,
            "Stops the merge in progress and goes back to where it started.",
        ));
    }
    at_most(a, 1, "merge")?;
    let Some(from) = a.pos.first() else {
        return Err("Name the branch to merge.".into());
    };
    Ok(Out::action(
        GitAction::Merge { from: from.clone() },
        format!("Merges {from} into the current branch (moves forward when it can)."),
    )
    .differs(MERGE_MESSAGE))
}

/// `[<remote> [<branch>]]` must be the current branch's upstream (what RepoTailor pulls and
/// pushes).
fn upstream_matches(a: &Args, ctx: &Ctx, what: &str) -> Result<(), String> {
    if a.pos.is_empty() {
        return Ok(());
    }
    let current = ctx.current();
    let upstream = current.as_deref().and_then(|c| ctx.upstream_of(c));
    let Some(up) = upstream else {
        if !ctx.known() {
            return Err(need_repo(&format!("Which branch {what}")));
        }
        return Err(format!(
            "The current branch has no upstream; RepoTailor {what} only the upstream. Publish it first: git push -u <remote> <branch>."
        ));
    };
    let (remote, branch) = up.split_once('/').unwrap_or((up.as_str(), ""));
    let ok = match a.pos.as_slice() {
        [r] => r == remote,
        [r, b] => r == remote && (b == branch || b.strip_prefix("refs/heads/") == Some(branch)),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "RepoTailor {what} the current branch's upstream ({up}). For another branch: git fetch, then git merge <remote>/<branch>."
        ))
    }
}

fn pull(a: &Args, ctx: &Ctx) -> Res {
    at_most(a, 2, "pull")?;
    upstream_matches(a, ctx, "pulls")?;
    let rebase = if a.has("-r") {
        true
    } else if a.has("--no-rebase") {
        false
    } else {
        ctx.pull_rebases().unwrap_or(false)
    };
    Ok(if rebase {
        Out::action(
            GitAction::PullRebase,
            "Fetches the upstream, then puts your commits on top of it.",
        )
    } else {
        Out::action(
            GitAction::Pull,
            "Fetches the upstream and merges it into the current branch (moves forward when it can).",
        )
        .differs(MERGE_MESSAGE)
    })
}

fn push(a: &Args, ctx: &Ctx) -> Res {
    at_most(a, 3, "push")?;
    let current = ctx.current();
    let mut pos: Vec<String> = a.pos.clone();
    if pos.iter().any(|p| p.contains(':')) {
        return Err("Refspecs (a:b) are not run here. Run this in a terminal.".into());
    }
    // `git push <remote> tag <name>`.
    if pos.len() == 3 {
        if pos[1] != "tag" {
            return Err("RepoTailor pushes one branch or one tag at a time.".into());
        }
        return Ok(push_tag(&pos[2], &pos[0]));
    }
    if pos.get(1).map(String::as_str) == Some("HEAD") {
        pos[1] = current
            .clone()
            .ok_or_else(|| need_repo("The current branch (HEAD)"))?;
    }
    if a.has("--force-with-lease") {
        return force_push(a, ctx, &pos);
    }
    if a.has("-u") {
        let (remote, branch) = match pos.as_slice() {
            [r, b] => (r.clone(), b.clone()),
            [r] => (
                r.clone(),
                current
                    .clone()
                    .ok_or_else(|| need_repo("The current branch"))?,
            ),
            _ => return Err("Name the remote and the branch: git push -u origin <branch>.".into()),
        };
        return Ok(Out::action(
            GitAction::Publish {
                branch: branch.clone(),
                remote: remote.clone(),
            },
            format!("Pushes {branch} to {remote} and links it there (upstream)."),
        ));
    }
    match pos.as_slice() {
        [] => Ok(push_current()),
        [remote] => {
            upstream_matches(a, ctx, "pushes")?;
            let _ = remote;
            Ok(push_current())
        }
        [remote, name] => {
            if ctx.is_tag(name) == Some(true) && ctx.is_local(name) != Some(true) {
                return Ok(push_tag(name, remote));
            }
            let up = ctx.upstream_of(name);
            if current.as_deref() == Some(name.as_str())
                && up.as_deref() == Some(format!("{remote}/{name}").as_str())
            {
                return Ok(push_current());
            }
            Ok(Out::action(
                GitAction::Publish {
                    branch: name.clone(),
                    remote: remote.clone(),
                },
                format!("Pushes {name} to {remote}."),
            )
            .differs(format!(
                "RepoTailor also links {name} to {remote}/{name} (as git push -u does)."
            )))
        }
        _ => unreachable!("at most two words after the tag form"),
    }
}

fn push_current() -> Out {
    Out::action(
        GitAction::Push,
        "Pushes the current branch to its upstream (only when the server has nothing you lack).",
    )
}

fn push_tag(name: &str, remote: &str) -> Out {
    Out::action(
        GitAction::PushTag {
            name: name.to_owned(),
            remote: remote.to_owned(),
        },
        format!("Pushes the tag {name} to {remote}."),
    )
}

fn force_push(a: &Args, ctx: &Ctx, pos: &[String]) -> Res {
    let current = ctx.current();
    let (remote, branch) = match pos {
        [] => (None, None),
        [r] => (Some(r.clone()), None),
        [r, b] => (Some(r.clone()), Some(b.clone())),
        _ => return Err("RepoTailor force pushes one branch at a time.".into()),
    };
    let lease = a.value("--force-with-lease");
    let (lease_ref, lease_expect) = match lease {
        None => (None, None),
        Some(v) => match v.split_once(':') {
            Some((r, e)) => (Some(r.to_owned()), Some(e.to_owned())),
            None => (Some(v.to_owned()), None),
        },
    };
    let pushed = branch.clone().or_else(|| current.clone());
    if let (Some(l), Some(p)) = (&lease_ref, &pushed) {
        let l = l.strip_prefix("refs/heads/").unwrap_or(l);
        if l != p {
            return Err(format!(
                "The lease names {l} but {p} is pushed: RepoTailor leases the branch it pushes."
            ));
        }
    }
    let upstream = pushed.as_deref().and_then(|b| ctx.upstream_of(b));
    if let (Some(r), Some(up)) = (&remote, &upstream) {
        let (ur, ub) = up.split_once('/').unwrap_or((up.as_str(), ""));
        if r != ur || pushed.as_deref().is_some_and(|p| p != ub) {
            return Err(format!(
                "RepoTailor force pushes to the branch's upstream ({up}), not to {r}."
            ));
        }
    }
    let expect = match lease_expect {
        Some(e) => ctx.resolve(&e).unwrap_or(e),
        None => upstream
            .as_deref()
            .and_then(|u| ctx.tip(u))
            .unwrap_or_default(),
    };
    let shown_branch = pushed
        .clone()
        .unwrap_or_else(|| "the current branch".into());
    let branch = match (&branch, &current) {
        (Some(b), _) => Some(b.clone()),
        _ => None,
    };
    let lease_note = if expect.is_empty() {
        "where you last fetched it".to_owned()
    } else {
        format!("at {}", &expect[..expect.len().min(7)])
    };
    Ok(Out::action(
        GitAction::ForcePush { branch, expect },
        format!(
            "Replaces {shown_branch} on the server with yours, only while it is still {lease_note} (a backup keeps what it replaces)."
        ),
    ))
}

fn fetch(a: &Args) -> Res {
    at_most(a, 1, "fetch")?;
    if a.has("--all") && !a.pos.is_empty() {
        return Err("--all fetches every remote: leave out the remote name.".into());
    }
    let remote = a.pos.first().cloned();
    let summary = match &remote {
        Some(r) => format!("Downloads the new commits, branches and tags of {r}; your branches stay as they are."),
        None => "Downloads the new commits, branches and tags of the remotes; your branches stay as they are.".to_owned(),
    };
    Ok(Out::action(GitAction::Fetch { remote }, summary))
}

fn remote(verb: Option<&str>, a: &Args) -> Res {
    let p = &a.pos;
    let need = |n: usize, usage: &str| -> Result<(), String> {
        if p.len() == n {
            Ok(())
        } else {
            Err(format!("Usage: {usage}."))
        }
    };
    match verb {
        None | Some("show") => Ok(Out::view(
            CommandView::Graph { rev: None },
            "Lists the remotes: the side bar shows them with their branches.",
        )),
        Some("add") => {
            need(2, "git remote add <name> <url>")?;
            Ok(Out::action(
                GitAction::AddRemote {
                    name: p[0].clone(),
                    url: p[1].clone(),
                },
                format!("Adds the remote {} at {}.", p[0], p[1]),
            ))
        }
        Some("remove" | "rm") => {
            need(1, "git remote remove <name>")?;
            Ok(Out::action(
                GitAction::RemoveRemote { name: p[0].clone() },
                format!(
                    "Removes the remote {} and its remote branches here (the server keeps them).",
                    p[0]
                ),
            ))
        }
        Some("rename") => {
            need(2, "git remote rename <old> <new>")?;
            Ok(Out::action(
                GitAction::RenameRemote {
                    from: p[0].clone(),
                    to: p[1].clone(),
                },
                format!("Renames the remote {} to {}.", p[0], p[1]),
            ))
        }
        Some("set-url") => {
            need(2, "git remote set-url <name> <url>")?;
            Ok(Out::action(
                GitAction::SetRemoteUrl {
                    name: p[0].clone(),
                    url: p[1].clone(),
                },
                format!("Changes the address of the remote {} to {}.", p[0], p[1]),
            ))
        }
        Some(other) => Err(format!("git remote {other} is not supported. {TERMINAL}")),
    }
}

/// `stash@{n}`, `n` or nothing (0).
fn stash_index(p: Option<&String>) -> Result<u32, String> {
    let Some(p) = p else { return Ok(0) };
    let inner = p
        .strip_prefix("stash@{")
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(p);
    inner
        .parse()
        .map_err(|_| format!("\"{p}\" is not a parked change; use stash@{{n}}."))
}

fn stash(verb: Option<&str>, a: &Args, ctx: &Ctx) -> Res {
    match verb {
        None | Some("push") | Some("save") => {
            let (message, paths) = if verb == Some("save") {
                if a.after.is_some() {
                    return Err(
                        "git stash save takes no files; use git stash push -- <files>.".into(),
                    );
                }
                let m = a.pos.join(" ");
                (
                    if m.is_empty() {
                        a.value("-m").map(str::to_owned)
                    } else {
                        Some(m)
                    },
                    Vec::new(),
                )
            } else {
                let mut files = a.pos.clone();
                files.extend(a.after.clone().unwrap_or_default());
                if verb.is_none() && !a.pos.is_empty() {
                    return Err(format!(
                        "git stash {} is not a stash command RepoTailor knows. {TERMINAL}",
                        a.pos[0]
                    ));
                }
                (a.value("-m").map(str::to_owned), repo_paths(ctx, &files)?)
            };
            let what = if paths.is_empty() {
                "your uncommitted changes".to_owned()
            } else {
                format!("the changes of {}", shown(&paths))
            };
            let out = Out::action(
                GitAction::Stash {
                    message: message.clone(),
                    paths: paths.clone(),
                },
                format!("Parks {what} (git stash), so the files match the last commit."),
            );
            let untracked = ctx.files().map(|fs| {
                fs.iter().any(|f| {
                    f.state == tk_git_types::GitFileState::Untracked
                        && (paths.is_empty() || paths.iter().any(|p| under(&f.path, p)))
                })
            });
            let mut how = String::new();
            if !(a.has("-u") || untracked == Some(false)) {
                how.push_str("RepoTailor also parks new files that are not tracked yet (as git stash -u does); Git leaves them in place. ");
            }
            how.push_str(STASH_RECORD);
            Ok(out.differs(how))
        }
        Some(v @ ("pop" | "apply")) => {
            at_most(a, 1, "parked change")?;
            let index = stash_index(a.pos.first())?;
            let keep = v == "apply";
            Ok(Out::action(
                GitAction::Unstash { index, keep },
                if keep {
                    format!(
                        "Brings back the parked change stash@{{{index}}} and keeps it in the list."
                    )
                } else {
                    format!(
                        "Brings back the parked change stash@{{{index}}} and removes it from the list."
                    )
                },
            ))
        }
        Some("drop") => {
            at_most(a, 1, "parked change")?;
            let index = stash_index(a.pos.first())?;
            Ok(Out::action(
                GitAction::DropStash { index },
                format!("Deletes the parked change stash@{{{index}}} (a backup keeps it)."),
            ))
        }
        Some("list") => Ok(Out::view(
            CommandView::Graph { rev: None },
            "Lists the parked changes: the side bar shows them.",
        )),
        Some("show") => {
            at_most(a, 1, "parked change")?;
            let index = stash_index(a.pos.first())?;
            Ok(Out::view(
                CommandView::Commit {
                    rev: format!("stash@{{{index}}}"),
                },
                format!("Shows the parked change stash@{{{index}}}."),
            ))
        }
        Some(other) => Err(format!("git stash {other} is not supported. {TERMINAL}")),
    }
}

fn pick(a: &Args, sub: &str) -> Res {
    if a.has("--abort") {
        at_most(a, 0, "abort")?;
        return Ok(Out::action(
            GitAction::Abort,
            format!("Stops the {sub} in progress and goes back to where it started."),
        ));
    }
    at_most(a, 1, "commit")?;
    let Some(commit) = a.pos.first() else {
        return Err("Name the commit.".into());
    };
    if commit.contains("..") {
        return Err("Ranges of commits are not run here: one commit at a time.".into());
    }
    let commit = commit.clone();
    Ok(if sub == "revert" {
        Out::action(
            GitAction::Revert {
                commit: commit.clone(),
            },
            format!("Makes a new commit that undoes {commit}."),
        )
    } else {
        Out::action(
            GitAction::CherryPick {
                commit: commit.clone(),
            },
            format!("Copies the changes of {commit} onto the current branch as a new commit."),
        )
    })
}

fn reset(a: &Args, ctx: &Ctx) -> Res {
    let mode = if a.has("--hard") {
        Some(GitResetMode::Discard)
    } else if a.has("--soft") || a.has("--mixed") {
        Some(GitResetMode::KeepChanges)
    } else {
        None
    };
    // Paths: after `--`, or the words after the first when it is a revision.
    let (rev, paths): (Option<String>, Vec<String>) = match &a.after {
        Some(after) => {
            at_most(a, 1, "source")?;
            (a.pos.first().cloned(), after.clone())
        }
        None => match a.pos.as_slice() {
            [] => (None, Vec::new()),
            [one]
                if ctx.resolve(one).is_none()
                    && ctx.exists(&repo_path(ctx, one).unwrap_or_default()) == Some(true) =>
            {
                (None, vec![one.clone()])
            }
            [one] => (Some(one.clone()), Vec::new()),
            [first, rest @ ..] => (Some(first.clone()), rest.to_vec()),
        },
    };
    let unstage =
        !paths.is_empty() || (mode.is_none() && rev.as_deref().is_none_or(|r| is_head(r, ctx)));
    if unstage {
        if mode.is_some() && !paths.is_empty() {
            return Err("git reset with files does not take --hard, --soft or --mixed.".into());
        }
        if let Some(r) = &rev
            && !is_head(r, ctx)
        {
            return Err(format!(
                "Staging the files of {r} is not run here; to take files from {r} use git restore --source={r} <files>."
            ));
        }
        let paths = if paths.is_empty() {
            vec!["/".to_owned()]
        } else {
            repo_paths(ctx, &paths)?
        };
        return Ok(Out::write(
            CommandStep::Unstage {
                paths: paths.clone(),
            },
            format!("Unstages {}; the files keep their content.", shown(&paths)),
        ));
    }
    let target = rev.unwrap_or_else(|| "HEAD".into());
    let mode = mode.unwrap_or(GitResetMode::KeepChanges);
    let out = match mode {
        GitResetMode::Discard => Out::action(
            GitAction::Reset {
                target: target.clone(),
                mode,
            },
            format!(
                "Moves the current branch to {target} and makes the files match it; uncommitted changes are thrown away (a backup keeps them)."
            ),
        ),
        GitResetMode::KeepChanges => Out::action(
            GitAction::Reset {
                target: target.clone(),
                mode,
            },
            format!(
                "Moves the current branch to {target}; the files keep their content and show as changes."
            ),
        ),
    };
    Ok(if a.has("--soft") {
        out.differs("Git keeps the changes staged; RepoTailor unstages them (as --mixed). The files are the same.")
    } else {
        out
    })
}

fn is_head(rev: &str, ctx: &Ctx) -> bool {
    rev == "HEAD" || rev == "@" || {
        match (ctx.resolve(rev), ctx.resolve("HEAD")) {
            (Some(a), Some(b)) => a == b && ctx.is_local(rev) != Some(true),
            _ => false,
        }
    }
}

fn restore(a: &Args, ctx: &Ctx) -> Res {
    let mut files = a.pos.clone();
    files.extend(a.after.clone().unwrap_or_default());
    if files.is_empty() {
        return Err("Name the files to restore (. for all).".into());
    }
    let paths = repo_paths(ctx, &files)?;
    let source = a.value("-s").map(str::to_owned);
    let staged = a.has("-S");
    let worktree = a.has("-W") || !staged;
    match (staged, worktree, source) {
        (true, false, src) => {
            if let Some(s) = &src
                && !is_head(s, ctx)
            {
                return Err(format!(
                    "Staging the files of {s} is not run here. {TERMINAL}"
                ));
            }
            Ok(Out::write(
                CommandStep::Unstage {
                    paths: paths.clone(),
                },
                format!("Unstages {}; the files keep their content.", shown(&paths)),
            ))
        }
        (false, true, None) => Ok(discard(paths, ctx)),
        (staged, _, src) => {
            let rev = src.unwrap_or_else(|| "HEAD".into());
            let out = Out::action(
                GitAction::RestoreFiles {
                    rev: rev.clone(),
                    paths: paths.clone(),
                },
                format!(
                    "Makes the working files {} what {rev} has (a backup keeps them as they are).",
                    shown(&paths)
                ),
            );
            Ok(if staged {
                out.differs(restore_stages(&rev))
            } else {
                out
            })
        }
    }
}

/// The difference of a restore that Git also stages.
fn restore_stages(rev: &str) -> String {
    format!(
        "Git also stages the files as {rev} has them; RepoTailor changes the working files only (stage them afterwards for the same index)."
    )
}

fn tag(a: &Args) -> Res {
    if a.has("-d") {
        at_most(a, 1, "tag")?;
        let Some(name) = a.pos.first() else {
            return Err("Name the tag to delete.".into());
        };
        return Ok(Out::action(
            GitAction::DeleteTag { name: name.clone() },
            format!("Deletes the tag {name} here (not on the server)."),
        ));
    }
    if a.pos.is_empty() || a.has("-l") || a.has("-n") {
        return Ok(Out::view(
            CommandView::Graph { rev: None },
            "Lists the tags: the side bar shows them, with the graph.",
        ));
    }
    at_most(a, 2, "tag")?;
    let messages = a.values("-m");
    let message = (!messages.is_empty()).then(|| messages.join("\n\n"));
    if a.has("-a") && message.is_none() {
        return Err(
            "An annotated tag needs a message: add -m \"<message>\" (no editor is opened).".into(),
        );
    }
    let name = a.pos[0].clone();
    let target = a.pos.get(1).cloned().unwrap_or_else(|| "HEAD".into());
    let at = if target == "HEAD" {
        "the current commit".to_owned()
    } else {
        target.clone()
    };
    let summary = if message.is_some() {
        format!("Creates the annotated tag {name} at {at}.")
    } else {
        format!("Creates the tag {name} at {at}.")
    };
    Ok(Out::action(
        GitAction::CreateTag {
            name,
            target,
            message,
        },
        summary,
    ))
}

/// The tracked files that differ from the last commit (what `git commit -a` takes).
fn tracked_changes(ctx: &Ctx) -> Result<Vec<String>, String> {
    let files = ctx
        .files()
        .ok_or_else(|| need_repo("Which files -a takes"))?;
    Ok(files
        .iter()
        .filter(|f| f.state != tk_git_types::GitFileState::Untracked)
        .map(|f| f.path.clone())
        .collect())
}

fn commit(a: &Args, ctx: &Ctx) -> Res {
    let mut message: Option<String> = {
        let ms = a.values("-m");
        (!ms.is_empty()).then(|| ms.join("\n\n"))
    };
    if let Some(target) = a.value("--fixup") {
        if message.is_some() {
            return Err("--fixup writes the message itself: leave out -m.".into());
        }
        if target.contains(':') {
            return Err(format!("--fixup={target} is not supported. {TERMINAL}"));
        }
        let subject = ctx
            .subject(target)
            .ok_or_else(|| need_repo(&format!("The subject of {target}")))?;
        message = Some(format!("fixup! {subject}"));
    }
    if a.has("-s") {
        let id = ctx
            .identity()
            .ok_or_else(|| need_repo("Your name and email for Signed-off-by"))?;
        let line = format!("Signed-off-by: {} <{}>", id.name, id.email);
        message = message.map(|m| {
            if m.lines().any(|l| l == line) {
                m
            } else {
                format!("{}\n\n{line}", m.trim_end())
            }
        });
    }
    let mut files = a.pos.clone();
    files.extend(a.after.clone().unwrap_or_default());
    let paths = if a.has("-a") {
        if !files.is_empty() {
            return Err("-a takes every tracked file: leave out the file names.".into());
        }
        tracked_changes(ctx)?
    } else {
        repo_paths(ctx, &files)?
    };
    let only_message = a.has("-o") && paths.is_empty() && !a.has("-a");
    if a.has("--amend") {
        if message.is_none() && !a.has("--no-edit") {
            return Err("Git would open an editor for the message: add --no-edit to keep it, or -m \"<message>\".".into());
        }
        let staged = paths.is_empty() && !only_message && !a.has("-a");
        let summary = match (&message, staged, paths.is_empty()) {
            (Some(_), false, true) => "Replaces the last commit's message (a backup keeps the old commit).".to_owned(),
            (_, true, _) => "Replaces the last commit with one that also holds the staged changes (a backup keeps the old commit).".to_owned(),
            _ => format!("Replaces the last commit with one that also holds the changes of {} (a backup keeps the old commit).", shown(&paths)),
        };
        let out = Out::action(
            GitAction::Amend {
                message,
                paths,
                staged,
            },
            summary,
        );
        // RepoTailor refuses to amend a commit that is already on the upstream; Git does it.
        return Ok(match ctx.current().and_then(|b| ctx.upstream_of(&b)) {
            Some(up) => out.differs(format!(
                "When the last commit is already on {up}, RepoTailor refuses (amending it rewrites history others may have; make a new commit); Git amends it, and the next push needs --force-with-lease."
            )),
            None => out,
        });
    }
    let Some(message) = message else {
        return Err("Git would open an editor for the message: add -m \"<message>\", or use the commit form.".into());
    };
    let staged = paths.is_empty() && !a.has("-a");
    if a.has("-a") && paths.is_empty() {
        return Err("Nothing to commit: no tracked file changed.".into());
    }
    let summary = if staged {
        "Commits the staged changes.".to_owned()
    } else {
        format!("Commits the changes of {}.", shown(&paths))
    };
    Ok(Out::action(
        GitAction::Commit {
            message,
            paths,
            staged,
        },
        summary,
    ))
}

fn rebase(a: &Args, ctx: &Ctx) -> Res {
    for (key, action, summary) in [
        (
            "--continue",
            GitAction::RebaseContinue { message: None },
            "Goes on with the rebase after the conflicts are resolved.",
        ),
        (
            "--skip",
            GitAction::RebaseSkip,
            "Leaves out the commit that stopped and goes on with the rebase.",
        ),
        (
            "--abort",
            GitAction::Abort,
            "Stops the rebase and goes back to where it started.",
        ),
    ] {
        if a.has(key) {
            at_most(a, 0, key)?;
            return Ok(Out::action(action, summary));
        }
    }
    at_most(a, 2, "rebase")?;
    let current = ctx.current();
    let upstream = match a.pos.first() {
        Some(u) => u.clone(),
        None => current
            .as_deref()
            .and_then(|c| ctx.upstream_of(c))
            .ok_or_else(|| {
                if ctx.known() {
                    "The current branch has no upstream: name the branch to rebase onto.".to_owned()
                } else {
                    "Name the branch to rebase onto.".to_owned()
                }
            })?,
    };
    let branch = a.pos.get(1).cloned();
    let autosquash = a.has("--autosquash") && !a.has("--no-autosquash");
    if a.has("-i") {
        if a.has("--onto") || branch.is_some() {
            return Err("The rebase editor starts from the current branch and one base: git rebase -i <base>.".into());
        }
        return Ok(Out::view(
            CommandView::RebaseEditor {
                onto: upstream.clone(),
            },
            format!(
                "Opens the rebase editor for the commits after {upstream}: reorder, edit, squash or drop them, then start."
            ),
        ));
    }
    let onto = a.value("--onto").map(str::to_owned);
    let (onto, up) = match onto {
        Some(o) => (o, Some(upstream.clone())),
        None => (upstream.clone(), None),
    };
    let which = branch
        .clone()
        .unwrap_or_else(|| "the current branch".into());
    let out = Out::action(
        GitAction::Rebase {
            branch: branch.clone(),
            onto: onto.clone(),
            upstream: up,
            steps: Vec::new(),
            autosquash,
            allow_published: false,
        },
        format!(
            "Puts the commits of {which} after {upstream} on top of {onto} (a backup keeps the old ones)."
        ),
    );
    Ok(match &branch {
        Some(b) if current.as_deref() != Some(b.as_str()) => out.differs(format!(
            "Git also switches to {b}; RepoTailor rebases it where it is and you stay on your branch."
        )),
        _ if autosquash => out.differs(
            "RepoTailor folds the fixup! and squash! commits in, as Git 2.44 and later do; older Git applies --autosquash only with -i and leaves them as they are.",
        ),
        _ => out,
    })
}

fn add(a: &Args, ctx: &Ctx) -> Res {
    let mut files = a.pos.clone();
    files.extend(a.after.clone().unwrap_or_default());
    let mut paths = repo_paths(ctx, &files)?;
    if paths.is_empty() {
        if !a.has("-A") && !a.has("-u") {
            return Err("Name the files to stage (. for all).".into());
        }
        paths.push("/".into());
    }
    if a.has("-u") {
        let tracked = tracked_changes(ctx)?;
        paths = tracked
            .into_iter()
            .filter(|f| paths.iter().any(|p| under(f, p)))
            .collect();
        if paths.is_empty() {
            return Err("No tracked file changed.".into());
        }
    }
    Ok(Out::write(
        CommandStep::Stage {
            paths: paths.clone(),
        },
        format!(
            "Stages {} as it is now, for the next commit.",
            shown(&paths)
        ),
    ))
}

fn rm(a: &Args, ctx: &Ctx) -> Res {
    if !a.has("--cached") {
        return Err("git rm also deletes the files. RepoTailor runs only git rm --cached (stop tracking, keep the files); delete files in your editor or file manager.".into());
    }
    let mut files = a.pos.clone();
    files.extend(a.after.clone().unwrap_or_default());
    if files.is_empty() {
        return Err("Name the files to stop tracking.".into());
    }
    let paths = repo_paths(ctx, &files)?;
    if !a.has("-r") {
        for p in &paths {
            if p == "/" || ctx.is_dir(p) == Some(true) {
                return Err(format!(
                    "{} is a folder: add -r, as Git asks.",
                    p.trim_start_matches('/')
                ));
            }
        }
    }
    Ok(Out::write(
        CommandStep::Untrack {
            paths: paths.clone(),
        },
        format!(
            "Stops tracking {}: removed from the index, kept on disk; the next commit records the removal.",
            shown(&paths)
        ),
    ))
}

fn clone(a: &Args) -> Res {
    at_most(a, 2, "clone")?;
    let Some(url) = a.pos.first() else {
        return Err("Name the address to clone.".into());
    };
    let (parent, name) = match a.pos.get(1) {
        None => (None, None),
        Some(dir) => {
            let d = dir.trim_end_matches('/');
            match d.rsplit_once('/') {
                Some((p, n)) if std::path::Path::new(p).is_absolute() || p.is_empty() => (
                    Some(if p.is_empty() {
                        "/".to_owned()
                    } else {
                        p.to_owned()
                    }),
                    Some(n.to_owned()),
                ),
                Some(_) => {
                    return Err(format!(
                        "\"{dir}\" is relative to a folder RepoTailor does not know: give a name or a full path."
                    ));
                }
                None => (None, Some(d.to_owned())),
            }
        }
    };
    Ok(Out {
        kind: CommandKind::Write,
        step: CommandStep::Clone {
            request: CloneRequest {
                url: url.clone(),
                parent,
                name,
                branch: a.value("-b").map(str::to_owned),
            },
        },
        summary: format!("Clones {url} into a new folder (the clone dialog, filled in)."),
        difference: None,
    })
}

fn log(a: &Args) -> Res {
    if a.after.as_ref().is_some_and(|p| !p.is_empty()) {
        return Err("The history of a file: open the file and choose \"File history\".".into());
    }
    at_most(a, 1, "log")?;
    let rev = a.pos.first().cloned();
    if rev.as_deref().is_some_and(|r| r.contains("..")) {
        return Err("Ranges are not shown here: the graph shows both branches.".into());
    }
    let summary = match &rev {
        Some(r) => format!("Shows the history of {r}: the graph."),
        None => "Shows the history: the graph.".to_owned(),
    };
    Ok(Out::view(CommandView::Graph { rev }, summary))
}

fn diff(a: &Args, ctx: &Ctx) -> Res {
    let paths = a.after.clone().unwrap_or_default();
    if paths.len() > 1 {
        return Err("The diff view shows one file or all: name one file.".into());
    }
    let path = paths.first().map(|p| repo_path(ctx, p)).transpose()?;
    at_most(a, 2, "diff")?;
    let mut revs = a.pos.clone();
    if let [one] = revs.as_slice() {
        if one.contains("...") {
            return Err("a...b (from the merge base) is not shown here. Use a..b.".into());
        }
        if let Some((x, y)) = one.split_once("..") {
            revs = vec![x.to_owned(), y.to_owned()];
        }
    }
    if a.has("--staged") && !revs.is_empty() {
        return Err("--staged with a commit is not shown here. Leave out the commit.".into());
    }
    Ok(match revs.as_slice() {
        [] => Out::view(
            CommandView::Changes,
            "Shows the uncommitted changes: the changes view.",
        ),
        [from] => Out::view(
            CommandView::Diff {
                from: from.clone(),
                to: None,
                path,
            },
            format!("Shows what changed since {from}."),
        ),
        [from, to] => Out::view(
            CommandView::Diff {
                from: from.clone(),
                to: Some(to.clone()),
                path,
            },
            format!("Shows what changed from {from} to {to}."),
        ),
        _ => unreachable!("at most two revisions"),
    })
}

fn show(a: &Args) -> Res {
    at_most(a, 1, "show")?;
    let rev = a.pos.first().cloned().unwrap_or_else(|| "HEAD".into());
    if rev.contains(':') {
        return Err("A file at a commit: open the file tree at that commit instead.".into());
    }
    Ok(Out::view(
        CommandView::Commit { rev: rev.clone() },
        format!("Shows the commit {rev} with its changes."),
    ))
}

fn blame(a: &Args, ctx: &Ctx) -> Res {
    let (rev, path) = match (&a.after, a.pos.as_slice()) {
        (Some(after), pos) if after.len() == 1 && pos.len() <= 1 => {
            (pos.first().cloned(), after[0].clone())
        }
        (None, [path]) => (None, path.clone()),
        (None, [rev, path]) => (Some(rev.clone()), path.clone()),
        _ => return Err("Name one file: git blame [<commit>] <file>.".into()),
    };
    let path = repo_path(ctx, &path)?;
    Ok(Out::view(
        CommandView::Blame {
            path: path.clone(),
            rev,
        },
        format!(
            "Shows who last changed each line of {}.",
            path.trim_start_matches('/')
        ),
    ))
}

// ---- one command -----------------------------------------------------------------------------

/// Git's commands that RepoTailor does not translate (they are explained as Git's, not as
/// unknown words or aliases).
const OTHER_GIT: &[&str] = &[
    "am",
    "apply",
    "archive",
    "bisect",
    "bundle",
    "cat-file",
    "citool",
    "clean",
    "config",
    "count-objects",
    "credential",
    "describe",
    "difftool",
    "fetch-pack",
    "filter-branch",
    "fsck",
    "format-patch",
    "gc",
    "grep",
    "gui",
    "hash-object",
    "help",
    "init",
    "instaweb",
    "interpret-trailers",
    "lfs",
    "ls-files",
    "ls-remote",
    "ls-tree",
    "maintenance",
    "merge-base",
    "mergetool",
    "mktree",
    "mv",
    "notes",
    "prune",
    "range-diff",
    "reflog",
    "repack",
    "replace",
    "request-pull",
    "rerere",
    "rev-list",
    "rev-parse",
    "send-email",
    "shortlog",
    "show-branch",
    "show-ref",
    "sparse-checkout",
    "submodule",
    "symbolic-ref",
    "update-index",
    "update-ref",
    "var",
    "verify-commit",
    "verify-tag",
    "version",
    "whatchanged",
    "worktree",
    "flow",
    "for-each-ref",
    "init-db",
    "cherry",
];

fn global_option(w: &str) -> Option<String> {
    let why = match w {
        "-C" => {
            "git -C runs the command in another folder; RepoTailor runs it in the open repository. Leave out -C and open that repository."
        }
        "-c" => {
            "git -c changes a setting for this one command; RepoTailor does not. Leave out -c, or run this in a terminal."
        }
        _ if w.starts_with("--git-dir")
            || w.starts_with("--work-tree")
            || w.starts_with("--namespace") =>
        {
            "It points Git at another repository; RepoTailor runs in the open repository."
        }
        "--help" | "-h" | "--version" | "--exec-path" | "--html-path" | "--man-path" => {
            "Help and version are shown by Git itself. Run this in a terminal."
        }
        _ => "Options before the subcommand change how Git runs; RepoTailor does not take them.",
    };
    Some(format!("{w}: {why}"))
}

pub(crate) fn command(words: Vec<String>, problem: Option<String>, ctx: &Ctx) -> ParsedCommand {
    let is_git = words.first().map(String::as_str) == Some("git");
    let unsupported = |words: Vec<String>, summary: String, reason: String| ParsedCommand {
        argv: words,
        kind: CommandKind::Unsupported,
        step: None,
        summary,
        flags: Vec::new(),
        exact: false,
        difference: None,
        reason: Some(reason),
    };
    if !is_git {
        let reason = problem.unwrap_or_else(|| {
            "Only git commands are understood; RepoTailor runs no other programs. Run this in a terminal.".to_owned()
        });
        return ParsedCommand {
            argv: words,
            kind: CommandKind::NotGit,
            step: None,
            summary: "Not a Git command.".into(),
            flags: Vec::new(),
            exact: false,
            difference: None,
            reason: Some(reason),
        };
    }
    if let Some(p) = problem {
        let sub = words.get(1).cloned().unwrap_or_default();
        return unsupported(words, format!("git {sub}, with shell syntax around it."), p);
    }
    let Some(sub) = words.get(1).cloned() else {
        return unsupported(
            words,
            "git without a command.".into(),
            "Name a Git command, e.g. git status.".into(),
        );
    };
    if sub.starts_with('-') {
        let reason = global_option(&sub).unwrap_or_default();
        return unsupported(
            words,
            format!("git with the option {sub} before the command."),
            reason,
        );
    }
    // `rm` is in the table only with `--cached`.
    let rest: Vec<String> = words[2..].to_vec();
    if rest.iter().any(|w| w == "--help" || w == "-h") {
        return unsupported(
            words,
            format!("Help for git {sub}."),
            "Help is shown by Git itself. Run this in a terminal.".into(),
        );
    }
    if !super::SUPPORTED.contains(&sub.as_str()) {
        let reason = if let Some(alias) = ctx.alias(&sub) {
            format!(
                "git {sub} is your alias for \"{alias}\". RepoTailor does not expand aliases: paste the command it stands for."
            )
        } else if OTHER_GIT.contains(&sub.as_str()) {
            format!("git {sub} is not one of the commands RepoTailor runs. {TERMINAL}")
        } else {
            format!(
                "git {sub} is not a Git command RepoTailor knows (perhaps an alias). Paste the command it stands for, or run this in a terminal."
            )
        };
        return unsupported(words, format!("git {sub}."), reason);
    }
    match translate(&sub, &rest, ctx) {
        Ok((mut out, flags)) => {
            if let CommandStep::Action {
                action: GitAction::Switch { target },
            } = &out.step
                && out.difference.is_none()
                && ctx.parks(target)
            {
                out.difference = Some(PARKS.into());
            }
            ParsedCommand {
                argv: words,
                kind: out.kind,
                step: Some(out.step),
                summary: out.summary,
                flags,
                exact: out.difference.is_none(),
                difference: out.difference,
                reason: None,
            }
        }
        Err(reason) => {
            let flags = args(
                &sub,
                if matches!(sub.as_str(), "stash" | "remote")
                    && rest.first().is_some_and(|w| !w.starts_with('-'))
                {
                    &rest[1..]
                } else {
                    &rest
                },
            )
            .map(|a| a.notes())
            .unwrap_or_default();
            let mut p = unsupported(words, format!("git {sub}."), reason);
            p.flags = flags;
            p
        }
    }
}
