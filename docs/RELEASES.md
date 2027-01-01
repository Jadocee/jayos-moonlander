# Releases

A jayos-moonlander release is a signed tag, `vMAJOR.MINOR.PATCH`, on `main`,
whose `VERSION` file says `MAJOR.MINOR.PATCH` -- and `Cargo.toml`'s version
and the checkout recipe's `pkgver` say the same, which
`tests/shell/test-packaging.sh` holds. JayOS builds a release and nothing
else: its recipe, `pkgbuilds/jayos-moonlander/PKGBUILD` there, pins one by tag
and by commit, and its suites hold its `moonlander.sh`, its Moonlander setup
and its doctor to the same release's `contract/`, udev rule and install file,
which it vendors. Releases since the day the code moved here, 2026-11-12,
because a recipe that built whatever `main` held at the moment of the build
would let two machines a day apart hold two packages under one version, and
JayOS's copy of the contract name a commit `main` had moved past. The scripts here are jayos-bluetooth's, which
are jayos-audio's, with the name changed, so one key and one habit sign all
four.

## Making one

On `main`, up to date with origin, with `VERSION`, `Cargo.toml` and
`packaging/arch/PKGBUILD` raised to the version to release and that commit
pushed:

    tools/release.sh            # a dry run: the version, and every refusal
    tools/release.sh --apply    # the signed tag, checked and pushed

It refuses a branch other than `main`, a `main` that is not `origin/main`,
changes to tracked files, a `VERSION` that is not `MAJOR.MINOR.PATCH` or not
newer than the newest release, a commit already released, a commit whose
`tools/check.sh` does not pass -- run in a worktree of the commit itself,
since this repository has no CI and that check, the daemon's tests against a
fake Keymapp and a fake board among it, is the gate a release stands on --
signing that is not
SSH, no signing key, and a `.github/allowed_signers` on `origin/main` with no
key in it. The releases it counts are origin's tags, not the clone's: a tag
made in a clone and never pushed is no release. After the tag is made it is
verified against `origin/main`'s `.github/allowed_signers`, as the workflow
will verify it, and a tag that fails is deleted before anything is pushed.

`.github/workflows/release.yml` runs on the pushed tag. It holds no key and
makes no tag: `tools/publish-release.sh verify` asks again that the tag is
annotated, signed by a key `origin/main`'s `.github/allowed_signers` lists --
`main`'s, never the tag's own tree's, so a tag cannot bring the key that signs
it -- on `main`, and that `VERSION` at the tag is its version;
`tools/check.sh` runs at the tag; `notes` writes the release's notes, the
commits since the release before it, counting only tags that verify as
releases; and `publish` makes the GitHub release with them.

It does that in two jobs, since 2026-12-06. The first verifies the tag and
runs the check under a token that can only read: the check runs cargo's build
scripts and every dependency's code, and a hosted runner's passwordless sudo
reaches the job's token in the runner's memory whether or not a step was
handed it. The second, the only job whose token can write, starts once the
first has passed, checks the tag out afresh, verifies it again, writes the
notes and publishes, running nothing but this repository's scripts and `gh`.
`tests/shell/test-release.sh` holds each job to its permission.

Ubuntu's runner has no mold, the linker the recipe builds with, so the
workflow installs it from Ubuntu's archive before the check. Without it the
check links with Rust's own linker and lists that link as not exercised.

The check holds every shell script to ShellCheck with
`--extended-analysis=false`, an option ShellCheck took from 0.10.0, since
2027-01-01. Ubuntu 24.04's archive carries 0.9.0, which refuses it, so the
workflow installs 0.12.0 from the project's own release before the check,
refused unless its tarball has the sha256 pinned beside the step. The machine
a release is made on needs ShellCheck 0.10 or later as well: without it the
check ends with that step not exercised, exit 2, and `tools/release.sh`
refuses the release.

Then, in JayOS, `tools/package-release.sh jayos-moonlander <version> --apply`
pins the release: it fetches the tag, verifies it against JayOS's own
`.github/allowed_signers`, writes its version and commit into the recipe, and
vendors its `contract/`, `share/udev/70-zsa-uaccess.rules` and
`packaging/arch/jayos-moonlander.install` into
`tools/fixtures/jayos-moonlander-contract/` there, with their sums. That is a
change to JayOS, made and committed there, and its suites say whether the
release still fits.

## Before the first release

Once, in the clone the release is made from:

1. The release key, the SSH key that signs JayOS's, jayos-audio's and
   jayos-bluetooth's releases, set as git's signing key: `git config
   gpg.format ssh` and `git config user.signingkey <the public key's file>`.
2. Its public half in `.github/allowed_signers`, one line in ssh-keygen's
   ALLOWED SIGNERS format with `namespaces="git"`, committed and merged to
   `main`. Every release is refused until then. Done on 2026-11-16, with
   the key JayOS's, jayos-audio's and jayos-bluetooth's files hold.
3. The same line in JayOS's `.github/allowed_signers`, which its
   `tools/package-release.sh` verifies a release against. Done there too.

## Each release

1. Raise `VERSION`, and `Cargo.toml` and the checkout recipe's `pkgver` with
   it, and merge that to `main`.
2. `tools/release.sh`, the dry run, on an up-to-date `main`.
3. `tools/release.sh --apply`, which signs, verifies and pushes the tag; the
   release workflow publishes its page.
4. In JayOS, `tools/package-release.sh jayos-moonlander <version> --apply`,
   then commit what it changed there.

The first is 1.0.0, the first version this package has, made on 2026-12-04
and published by the workflow, then a single job; JayOS's recipe pins it by
tag and commit. Before it, JayOS's recipe pinned none, JayOS could not build
this package, and its Moonlander setup stopped at the package with that said.

## What has run, and what has only been read

RUN, last on 2026-12-06, in a container that is not Arch (Ubuntu 24.04, Rust
1.100.1, OpenSSH installed for the release suite):

- `tests/shell/test-release.sh`, 59 assertions, against scratch repositories,
  a bare origin, and two keys `ssh-keygen` made for the run: every refusal
  above, a release made, signed, verified and pushed, two more after it, a
  stranger's key refused with the tag deleted unpushed, `verify` over a
  lightweight tag, an unsigned one, a stranger's, one off `main` and one whose
  `VERSION` says otherwise, the notes counted from the release before, and
  `publish`'s call of `gh release create` against a stand-in; and the
  workflow's two jobs, each held to its permission, with every action pinned
  by commit.
- `tests/shell/test-packaging.sh`, 44 assertions: the four versions agree;
  `steps.sh package`, from a scratch copy of the tree, installs exactly
  `contract/files.txt`, byte for byte and at the modes it should; `steps.sh
  check` refuses no build, a binary that links a library `depends=` does not
  install (read by the real readelf), and a suite that fails or exits 2; the
  recipe's four functions, run in errexit shells as makepkg runs them, call
  the four verbs `contract/steps.txt` lists and nothing else; and the install
  file's two functions against a stand-in udevadm.
- `tools/check.sh` over the tree: exit 0.

On GitHub's runners the workflow, as one job, verified, checked and published
v1.0.0 on 2026-12-04. Read, not run: makepkg, which this container does not
have, so neither recipe has run under it; pacman installing what it makes and
running the install file; and the workflow as two jobs.
