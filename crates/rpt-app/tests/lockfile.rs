// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 7, gate point E-2: lockfile conflicts solved by regenerating. Real `git` makes the
//! conflicts, real `npm` and `cargo` (when installed) regenerate; a double command covers
//! failures. The result is the operation `lockfile-regenerate`; its undo brings the conflict
//! back byte for byte.

#![cfg(unix)]

mod sync_fixture;
mod undo_support;

use std::path::{Path, PathBuf};
use std::process::Command;

use rpt_app::lockfile::{ACTION_REGENERATE, LockfileKind, LockfileService as _, Lockfiles};
use rpt_app::team::parse;
use sync_fixture::{git, read, snapshot, write, writer};

fn has(tool: &str) -> bool {
    let ok = Command::new(tool)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !ok {
        eprintln!("SKIPPED: `{tool}` is not installed, so its regeneration is not exercised here");
    }
    ok
}

/// What a user sees plus the index stages (the witness for "byte for byte").
fn witness(dir: &Path) -> String {
    format!(
        "{}\nstages:\n{}\n",
        snapshot(dir),
        git(dir, &["ls-files", "-s"])
    )
}

/// A repository where `ours` and `theirs` (each a list of (path, text)) were committed on top of
/// `base` and `git merge` stopped. `prepare` writes a side's files before its commit.
struct Merge {
    _tmp: tempfile::TempDir,
    work: PathBuf,
}

fn merge(base: impl FnOnce(&Path), ours: impl FnOnce(&Path), theirs: impl FnOnce(&Path)) -> Merge {
    let tmp = tempfile::tempdir().unwrap();
    let work = tk_git::canonical(tmp.path()).unwrap().join("work");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.name", "Ada"]);
    git(&work, &["config", "user.email", "ada@example.org"]);
    git(&work, &["config", "core.autocrlf", "false"]);
    base(&work);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "base"]);
    git(&work, &["checkout", "-q", "-b", "theirs"]);
    theirs(&work);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "theirs"]);
    git(&work, &["checkout", "-q", "main"]);
    ours(&work);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "ours"]);
    let out = Command::new("git")
        .args(["merge", "theirs", "-m", "merge"])
        .current_dir(&work)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.org")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.org")
        .output()
        .unwrap();
    assert!(!out.status.success(), "the merge was expected to conflict");
    Merge { _tmp: tmp, work }
}

fn run(dir: &Path, program: &str, args: &[&str]) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{program} {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---- npm ----------------------------------------------------------------------------------------

fn package_json(deps: &[&str], dev: &[&str]) -> String {
    let list = |names: &[&str]| {
        names
            .iter()
            .map(|n| format!("    \"{n}\": \"file:vendor/{n}\""))
            .collect::<Vec<_>>()
            .join(",\n")
    };
    format!(
        "{{\n  \"name\": \"demo\",\n  \"version\": \"1.0.0\",\n  \"dependencies\": {{\n{}\n  }},\n  \"license\": \"MIT\",\n  \"devDependencies\": {{\n{}\n  }}\n}}\n",
        list(deps),
        list(dev)
    )
}

fn vendor(dir: &Path, names: &[&str]) {
    for n in names {
        write(
            dir,
            &format!("vendor/{n}/package.json"),
            &format!("{{\"name\":\"{n}\",\"version\":\"1.0.0\"}}\n"),
        );
    }
}

fn npm_lock(dir: &Path) {
    run(
        dir,
        "npm",
        &["install", "--package-lock-only", "--ignore-scripts"],
    );
}

/// Ours adds the dependency `b`, theirs the devDependency `bb`: package.json merges cleanly, the
/// entries `node_modules/b` and `node_modules/bb` meet in the lockfile and conflict there.
fn npm_conflict() -> Merge {
    let m = merge(
        |w| {
            vendor(w, &["a", "b", "bb", "c"]);
            write(w, "package.json", &package_json(&["a"], &["c"]));
            npm_lock(w);
        },
        |w| {
            write(w, "package.json", &package_json(&["a", "b"], &["c"]));
            npm_lock(w);
        },
        |w| {
            write(w, "package.json", &package_json(&["a"], &["bb", "c"]));
            npm_lock(w);
        },
    );
    let status = git(&m.work, &["status", "--porcelain"]);
    assert!(status.contains("UU package-lock.json"), "{status}");
    assert!(!status.contains("package.json\n") || !status.contains("UU package.json"));
    m
}

#[test]
fn e2_npm_conflict_is_regenerated_with_exact_undo() {
    if !has("npm") {
        return;
    }
    let log = undo_support::log();
    let m = npm_conflict();
    let w = &m.work;
    let before = witness(w);
    let ops = log.count(w);

    let found = Lockfiles.conflicted(w).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let plan = Lockfiles.plan(w, "/package-lock.json").unwrap();
    assert_eq!(plan, found[0]);
    assert_eq!(plan.kind, LockfileKind::Npm);
    assert_eq!(
        plan.command,
        ["npm", "install", "--package-lock-only", "--ignore-scripts"]
    );
    assert_eq!(plan.cwd, "/");
    assert!(!plan.overridden);
    // Planning changes nothing.
    assert_eq!(witness(w), before);
    assert_eq!(log.count(w), ops);

    let r = Lockfiles.regenerate(w, &plan).unwrap();
    assert_eq!(r.operation.action, ACTION_REGENERATE);
    assert!(r.reload);
    let lock = read(w, "package-lock.json");
    assert!(!lock.contains("<<<<<<<") && !lock.contains(">>>>>>>"));
    for entry in [
        "node_modules/a\"",
        "node_modules/b\"",
        "node_modules/bb\"",
        "node_modules/c\"",
    ] {
        assert!(lock.contains(entry), "{entry} missing:\n{lock}");
    }
    // Resolved in the index, so the merge can be committed.
    assert_eq!(git(w, &["ls-files", "-u"]), "");
    assert_eq!(log.count(w), ops + 1);
    // Every other file stays as the merge left it.
    assert_eq!(
        read(w, "package.json"),
        package_json(&["a", "b"], &["bb", "c"])
    );
    git(w, &["commit", "-q", "--no-edit"]);
    assert_eq!(git(w, &["status", "--porcelain"]), "");

    // Undo of the commit is not part of this test; undo the regeneration on a second run.
}

#[test]
fn e2_undo_brings_the_conflict_back_byte_for_byte() {
    if !has("npm") {
        return;
    }
    let log = undo_support::log();
    let m = npm_conflict();
    let w = &m.work;
    let before = witness(w);
    let plan = Lockfiles.plan(w, "/package-lock.json").unwrap();
    let r = Lockfiles.regenerate(w, &plan).unwrap();
    assert_ne!(witness(w), before);
    writer().undo_operation(w, &r.operation.id).unwrap();
    assert_eq!(witness(w), before);
    assert!(git(w, &["status", "--porcelain"]).contains("UU package-lock.json"));
    assert!(read(w, "package-lock.json").contains("<<<<<<<"));
    // And it can be planned and run again.
    let again = Lockfiles.plan(w, "/package-lock.json").unwrap();
    Lockfiles.regenerate(w, &again).unwrap();
    assert_eq!(git(w, &["ls-files", "-u"]), "");
    assert!(log.count(w) >= 3);
}

// ---- cargo --------------------------------------------------------------------------------------

fn cargo_toml(deps: &[&str], dev: &[&str]) -> String {
    let list = |names: &[&str]| {
        names
            .iter()
            .map(|n| format!("{n} = {{ path = \"{n}\" }}\n"))
            .collect::<String>()
    };
    format!(
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{}\n[dev-dependencies]\n{}",
        list(deps),
        list(dev)
    )
}

fn crates(dir: &Path, names: &[&str]) {
    write(dir, "src/lib.rs", "");
    for n in names {
        write(
            dir,
            &format!("{n}/Cargo.toml"),
            &format!("[package]\nname = \"{n}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        );
        write(dir, &format!("{n}/src/lib.rs"), "");
    }
}

fn cargo_lock(dir: &Path) {
    run(dir, "cargo", &["generate-lockfile", "--offline"]);
}

fn cargo_conflict() -> Merge {
    let m = merge(
        |w| {
            crates(w, &["a", "b", "bb", "c"]);
            write(w, ".gitignore", "target\n");
            write(w, "Cargo.toml", &cargo_toml(&["a"], &["c"]));
            cargo_lock(w);
        },
        |w| {
            write(w, "Cargo.toml", &cargo_toml(&["a", "b"], &["c"]));
            cargo_lock(w);
        },
        |w| {
            write(w, "Cargo.toml", &cargo_toml(&["a"], &["bb", "c"]));
            cargo_lock(w);
        },
    );
    let status = git(&m.work, &["status", "--porcelain"]);
    assert!(status.contains("UU Cargo.lock"), "{status}");
    m
}

#[test]
fn e2_cargo_conflict_is_regenerated_without_touching_other_versions() {
    if !has("cargo") {
        return;
    }
    undo_support::log();
    let m = cargo_conflict();
    let w = &m.work;
    let before = witness(w);
    let plan = Lockfiles.plan(w, "/Cargo.lock").unwrap();
    assert_eq!(plan.kind, LockfileKind::Cargo);
    assert_eq!(plan.command, ["cargo", "update", "--workspace"]);
    let r = Lockfiles.regenerate(w, &plan).unwrap();
    let lock = read(w, "Cargo.lock");
    assert!(!lock.contains("<<<<<<<"));
    for name in ["a", "b", "bb", "c", "demo"] {
        assert!(
            lock.contains(&format!("name = \"{name}\"")),
            "{name}:\n{lock}"
        );
    }
    assert_eq!(git(w, &["ls-files", "-u"]), "");
    writer().undo_operation(w, &r.operation.id).unwrap();
    assert_eq!(witness(w), before);
}

// ---- failure, safety, overrides -----------------------------------------------------------------

fn override_with(w: &Path, command: &str) {
    write(
        w,
        ".repotailor.yml",
        &format!("version: 1\nlockfiles:\n  npm: {command}\n"),
    );
}

#[test]
fn e2_a_failing_or_missing_command_changes_nothing() {
    let log = undo_support::log();
    // The conflict is made by hand, so this test needs no npm.
    let m = merge(
        |w| {
            write(w, "package.json", "{}\n");
            write(w, "package-lock.json", "{\n  \"a\": 1,\n  \"b\": 2\n}\n");
        },
        |w| write(w, "package-lock.json", "{\n  \"a\": 1,\n  \"b\": 3\n}\n"),
        |w| write(w, "package-lock.json", "{\n  \"a\": 1,\n  \"b\": 4\n}\n"),
    );
    let w = &m.work;
    for (command, what) in [
        ("\"sh -c 'echo broken >&2; exit 3'\"", "exit code 3"),
        ("definitely-not-installed-tool-gt7", "could not be started"),
        // Succeeds but leaves nothing usable behind.
        (
            "\"sh -c 'printf \\\"<<<<<<< x\\\\n\\\" > package-lock.json'\"",
            "conflict markers",
        ),
        ("\"sh -c 'rm package-lock.json'\"", "no longer there"),
    ] {
        override_with(w, command);
        let before = witness(w);
        let ops = log.count(w);
        let plan = Lockfiles.plan(w, "/package-lock.json").unwrap();
        assert!(plan.overridden, "{plan:?}");
        let e = Lockfiles.regenerate(w, &plan).unwrap_err().to_string();
        assert!(e.contains(what), "{command}: {e}");
        assert!(e.contains("as it was"), "{e}");
        assert_eq!(witness(w), before, "{command}");
        assert_eq!(log.count(w), ops, "{command}");
    }
}

#[test]
fn e2_the_command_runs_on_ours_and_its_result_is_staged() {
    let log = undo_support::log();
    let m = merge(
        |w| write(w, "package-lock.json", "base\n"),
        |w| write(w, "package-lock.json", "ours\n"),
        |w| write(w, "package-lock.json", "theirs\n"),
    );
    let w = &m.work;
    // The double records what the file held when the command started and then writes its own.
    override_with(
        w,
        "\"sh -c 'cat package-lock.json > seen.txt; echo regenerated > package-lock.json'\"",
    );
    let plan = Lockfiles.plan(w, "/package-lock.json").unwrap();
    assert_eq!(plan.command[0], "sh");
    let r = Lockfiles.regenerate(w, &plan).unwrap();
    assert_eq!(
        read(w, "seen.txt"),
        "ours\n",
        "the lockfile is first set to ours"
    );
    assert_eq!(read(w, "package-lock.json"), "regenerated\n");
    assert_eq!(git(w, &["ls-files", "-u"]), "");
    assert_eq!(git(w, &["show", ":package-lock.json"]), "regenerated");
    assert_eq!(r.operation.action, ACTION_REGENERATE);
    assert!(log.count(w) >= 1);
}

/// The output arrives while the command runs, in print order, and without the secret.
#[cfg(unix)]
#[test]
fn e2_the_output_arrives_live_in_order_and_masked() {
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    let _log = undo_support::log();
    let m = merge(
        |w| write(w, "package-lock.json", "base\n"),
        |w| write(w, "package-lock.json", "ours\n"),
        |w| write(w, "package-lock.json", "theirs\n"),
    );
    let w = &m.work;
    let token = format!("ghp_{}", "1A2b3C4d5E6f7G8h9I0jKlMnOpQrStUvWxYz");
    override_with(
        w,
        &format!(
            "\"sh -c 'echo first; sleep 1; echo token {token}; echo err >&2; sleep 1; echo last; echo regenerated > package-lock.json'\""
        ),
    );
    let plan = Lockfiles.plan(w, "/package-lock.json").unwrap();
    let seen: Arc<Mutex<Vec<(Instant, String)>>> = Arc::default();
    let sink = {
        let seen = Arc::clone(&seen);
        Arc::new(move |data: &str| seen.lock().unwrap().push((Instant::now(), data.to_owned())))
    };
    let r = Lockfiles.regenerate_with(w, &plan, sink).unwrap();
    let ended = Instant::now();
    let seen = seen.lock().unwrap();
    let all: String = seen.iter().map(|(_, d)| d.as_str()).collect();
    assert_eq!(all.replace("***", "<m>"), "first\ntoken <m>\nerr\nlast\n");
    // (The command line itself carries the token here, as a test double; the output must not.)
    assert!(!all.contains(&token), "{all}");
    assert!(
        !r.message.contains(&format!("\ntoken {token}")),
        "{}",
        r.message
    );
    // The first line was there long before the command ended, the last one right before.
    let first = seen.first().unwrap().0;
    assert!(
        ended.duration_since(first).as_millis() >= 1500,
        "the first chunk came at the end"
    );
    assert!(seen.len() >= 3, "{seen:?}");
    // The result is the same as without a sink.
    assert!(r.message.contains("last"), "{}", r.message);
    assert_eq!(read(w, "package-lock.json"), "regenerated\n");
}

#[test]
fn e2_only_the_planned_command_of_a_conflicted_lockfile_runs() {
    undo_support::log();
    let m = merge(
        |w| {
            write(w, "package-lock.json", "base\n");
            write(w, "other.json", "base\n");
        },
        |w| {
            write(w, "package-lock.json", "ours\n");
            write(w, "other.json", "ours\n");
        },
        |w| {
            write(w, "package-lock.json", "theirs\n");
            write(w, "other.json", "theirs\n");
        },
    );
    let w = &m.work;
    let before = witness(w);
    let mut plan = Lockfiles.plan(w, "/package-lock.json").unwrap();
    // A command that is not the one planned is refused (the UI cannot smuggle one in).
    plan.command = vec!["touch".into(), "pwned".into()];
    let e = Lockfiles.regenerate(w, &plan).unwrap_err().to_string();
    assert!(e.contains("plan"), "{e}");
    assert_eq!(witness(w), before);
    // A file that is no lockfile, or no conflict, has no plan.
    assert!(Lockfiles.plan(w, "/other.json").is_err());
    assert!(Lockfiles.plan(w, "/../package-lock.json").is_err());
    // No conflict, no plan.
    git(
        w,
        &["checkout", "--ours", "package-lock.json", "other.json"],
    );
    git(w, &["add", "-A"]);
    assert!(Lockfiles.conflicted(w).unwrap().is_empty());
    assert!(Lockfiles.plan(w, "/package-lock.json").is_err());
}

#[test]
fn e2_every_kind_has_a_default_command_and_the_file_overrides_it() {
    for kind in LockfileKind::ALL {
        let cmd = kind.default_command();
        assert!(!cmd.is_empty() && !cmd[0].contains(' '), "{kind:?}");
        assert!(
            !cmd.contains(&"generate-lockfile"),
            "{kind:?}: that discards every locked version"
        );
    }
    let p = parse(
        "version: 1\nlockfiles:\n  npm: pnpm install --lockfile-only\n  cargo: [cargo, update, --workspace, --offline]\n",
    );
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    let rules = p.rules.unwrap();
    assert_eq!(
        rules.lockfiles[&LockfileKind::Npm],
        ["pnpm", "install", "--lockfile-only"]
    );
    assert_eq!(rules.lockfiles[&LockfileKind::Cargo].len(), 4);
    // Schema 1 without the key stays valid; unknown kinds, pipes and empty commands are
    // problems named with their line.
    assert!(parse("version: 1\n").rules.unwrap().lockfiles.is_empty());
    for bad in [
        "version: 1\nlockfiles:\n  nuget: dotnet restore\n",
        "version: 1\nlockfiles:\n  npm: npm i | tee x\n",
        "version: 1\nlockfiles:\n  npm: \"\"\n",
        "version: 1\nlockfiles:\n  npm: 3\n",
    ] {
        let p = parse(bad);
        assert!(!p.problems.is_empty(), "{bad}");
    }
}
