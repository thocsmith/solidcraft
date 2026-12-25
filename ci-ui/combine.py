#!/usr/bin/env python3
"""Put the listed branches onto main, for the "UI branches" workflow of a fork.

    combine.py plan                       try every merge; say what conflicts, which files and with whom
    combine.py checkout WHICH DIR         check out `main`, `all` or one branch (merged onto main) in DIR

branches.txt names main and each branch by full commit id, with the branch's merge base. Every merge
is made from those ids alone, with a fixed author and date, so every job gets the same commit. A
branch that conflicts is left out of `all`, the rest go on, and the run ends red.
"""
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.environ.get("GITHUB_REPOSITORY", "")
URLS = [f"https://github.com/{REPO}.git", "https://github.com/tangency-labs/solidcraft.git"]
SHA = re.compile(r"[0-9a-f]{40}\Z")
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,60}\Z")
FIXED = {f"GIT_{who}_{what}": value for who in ("AUTHOR", "COMMITTER")
         for what, value in (("NAME", "ui-ci"), ("EMAIL", "ui-ci@localhost"), ("DATE", "2026-01-01T00:00:00Z"))}


def read_list():
    main, branches = None, []
    for n, line in enumerate(open(os.path.join(HERE, "branches.txt"), encoding="utf-8"), 1):
        words = line.split("#")[0].split()
        if not words:
            continue
        name, shas = words[0], words[1:]
        if not NAME.match(name) or name == "all" or not all(SHA.match(s) for s in shas) or len(shas) != (1 if name == "main" else 2):
            sys.exit(f"::error::branches.txt line {n}: want `main SHA` or `NAME HEAD BASE`, full ids")
        if name == "main":
            main = shas[0]
        elif any(b["name"] == name for b in branches):
            sys.exit(f"::error::branches.txt line {n}: {name} is listed twice")
        else:
            branches.append({"name": name, "head": shas[0], "base": shas[1]})
    if not main:
        sys.exit("::error::branches.txt names no main")
    return main, branches


def read_jobs():
    """What to run, from jobs.txt: every job, or fewer when only part of it is wanted again."""
    known = ["check", "lint", "repo", "ui-tests", "engine-tests", "pictures"]
    words = [w for line in open(os.path.join(HERE, "jobs.txt"), encoding="utf-8") for w in line.split("#")[0].split()]
    if words == ["all"]:
        return known
    if not words or set(words) - set(known):
        sys.exit(f"::error::jobs.txt: want `all`, or some of {' '.join(known)}")
    return words


def git(*args, ok=(0,), **kw):
    r = subprocess.run(["git", *args], text=True, capture_output=True, env={**os.environ, **FIXED}, **kw)
    if r.returncode not in ok:
        sys.exit(f"::error::git {' '.join(args[:3])} failed: {r.stderr.strip()[-800:]}")
    return r


def fetch(shas):
    """Those commits alone, without their history: a merge needs only the two sides and the base."""
    if subprocess.run(["git", "rev-parse", "--git-dir"], capture_output=True).returncode:
        git("init", "-q")
        git("remote", "add", "origin", URLS[0])
        git("remote", "add", "upstream", URLS[1])
        git("config", "remote.origin.promisor", "true")
        git("config", "remote.origin.partialclonefilter", "blob:none")
    for sha in dict.fromkeys(shas):
        for remote in ("origin", "upstream"):
            r = subprocess.run(["git", "fetch", "-q", "--no-tags", "--depth=1", "--filter=blob:none", remote, sha], text=True, capture_output=True)
            if r.returncode == 0:
                break
        else:
            sys.exit(f"::error::commit {sha} is not on the fork or upstream: {r.stderr.strip()[-300:]}")


def merge(ours, branch):
    """(tree, conflicting files): `branch` merged into `ours`. Both sides are put straight onto the
    merge base first, as the fetched commits have no history to find it in."""
    sides = [git("commit-tree", f"{side}^{{tree}}", "-p", branch["base"], "-m", "side").stdout.strip() for side in (ours, branch["head"])]
    r = git("merge-tree", "--write-tree", "--name-only", "--no-messages", *sides, ok=(0, 1))
    tree, *files = r.stdout.split("\n")
    if r.returncode:
        return None, sorted({f for f in files if f})
    return tree, []


def commit(tree, main, message):
    return git("commit-tree", tree, "-p", main, "-m", message).stdout.strip()


def combine(main, branches, say=lambda text: None):
    """(commit, names in it, problems). The commit's one parent is main."""
    tip, inside, problems = main, [], []
    for b in branches:
        tree, files = merge(tip, b)
        if tree:
            tip = commit(tree, main, "main with " + ", ".join([*inside, b["name"]]))
            inside.append(b["name"])
            say(f"{b['name']}: merged")
            continue
        alone, own = merge(main, b)
        if not alone:
            problems.append({"branch": b["name"], "with": "main", "files": own})
            continue
        # Whose lines they are: each branch already in, alone with this one.
        found = False
        for other in [x for x in branches if x["name"] in inside]:
            t, _ = merge(main, other)
            clash = merge(commit(t, main, other["name"]), b)[1] if t else []
            if clash:
                found = True
                problems.append({"branch": b["name"], "with": other["name"], "files": clash})
        if not found:
            problems.append({"branch": b["name"], "with": "the branches before it together", "files": files})
    return tip, inside, problems


def output(**values):
    if os.environ.get("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
            f.writelines(f"{k}={v}\n" for k, v in values.items())


def summary(text):
    print(text)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(text + "\n")


def plan():
    main, branches = read_list()
    fetch([main, *(s for b in branches for s in (b["head"], b["base"]))])
    tip, inside, problems = combine(main, branches, print)
    tree = git("rev-parse", f"{tip}^{{tree}}").stdout.strip()
    main_tree = git("rev-parse", f"{main}^{{tree}}").stdout.strip()
    paths = git("diff", "--name-only", main, tip).stdout.split()
    broken = {p["branch"] for p in problems if p["with"] == "main"}
    lines = ["## What this run tested", "", "| Branch | Head | In the combined build |", "|---|---|---|", f"| main | `{main}` | |"]
    lines += [f"| {b['name']} | `{b['head']}` | {'yes' if b['name'] in inside else '**no: conflict**'} |" for b in branches]
    for p in problems:
        print(f"::error title=Merge conflict::{p['branch']} conflicts with {p['with']} in: {', '.join(p['files'])}")
        lines += ["", f"**{p['branch']} conflicts with {p['with']}** in:", *(f"- `{f}`" for f in p["files"])]
    lines += ["", f"Combined tree `{tree}`, {len(paths)} files changed."]
    summary("\n".join(lines))
    jobs = read_jobs()
    if branches and not any(p.startswith(("crates/engine/", "crates/doc/", "crates/engine-app/")) for p in paths):
        jobs = [j for j in jobs if j != "engine-tests"]
    output(checks=json.dumps(["all", *(b["name"] for b in branches if b["name"] not in broken)]), main=main, main_tree=main_tree, tree=tree,
           jobs=json.dumps(jobs), conflicts="true" if problems else "false")


def checkout(which, folder):
    main, branches = read_list()
    picked = {"main": [], "all": branches}.get(which, [b for b in branches if b["name"] == which])
    if which not in ("main", "all") and not picked:
        sys.exit(f"::error::no branch {which} in branches.txt")
    os.makedirs(folder, exist_ok=True)
    os.chdir(folder)
    fetch([main, *(s for b in picked for s in (b["head"], b["base"]))])
    tip, inside, _ = combine(main, picked)
    if picked and not inside:
        sys.exit(f"::error::{which} does not merge with main")
    git("checkout", "-q", "--detach", tip)
    git("update-ref", "refs/remotes/origin/main", main)
    print(f"{which}: main {main} with {', '.join(inside) or 'nothing'} -> {git('rev-parse', 'HEAD^{tree}').stdout.strip()}")


if __name__ == "__main__":
    if sys.argv[1:] == ["plan"]:
        plan()
    elif len(sys.argv) == 4 and sys.argv[1] == "checkout":
        checkout(sys.argv[2], sys.argv[3])
    else:
        sys.exit(__doc__)
