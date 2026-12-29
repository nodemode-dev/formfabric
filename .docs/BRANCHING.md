# Branching

## Model

`main` is the release branch. Work happens on short branches cut from `main` and merged by pull request. formcompiler builds releases from `compile_v*` branches cut from the head of `main`; it requires `ci.yml` to pass on that exact commit.

| Branch | Rule |
| --- | --- |
| `main` | always builds; CI runs on every push; never force pushed |
| `feat/*`, `fix/*` | code changes, one area per branch; merged by pull request |
| `docs/*` | changes to `README.md`, `CLAUDE.md`, `AGENTS.md`, `NOTICE.md` and `.docs/wiki/`; the wiki source is reviewed like code |
| `compile_v*.*.*` | created or moved to `main`'s head by the owner's `formai-build`, one per release build; never pushed or edited by hand |

Pull requests merge into `main` with a merge commit, through the owner's `fpush` (or `formpr`), once `ci.yml` passes. Never squash and never rebase-merge.

## Commits and pull requests

Every commit of nodemode-ai's own work has one author and committer, `nodemode-ai <mackin@nodemode.ai>`. A contributor, and any chat or agent working for one, commits under the contributor's own name and GitHub email instead, and nobody else's commits are re-authored, re-signed, squashed or rebased. Commits carry no `Co-Authored-By`, `Claude-Session` or other attribution trailer, except a `Co-authored-by:` naming a real person whose own work the commit uses, and pull requests carry no "Generated with" line. The release commit is the last of its series and reads `chore(release): X.Y.Z` (for example `chore(release): 0.48.1`). A change to a command, setting or screen updates its wiki page and the changelog in the same pull request.

## Release and tagging

Versions are semantic, written with dots (`0.17.0`, `1.0.0`). The root `VERSION` file, the sites listed by `python3 setup/version.py sites` and a `CHANGELOG.md` heading must agree (`python3 setup/version.py check`). Tags read `v*.*.*` and live on `main` only; formcompiler sets them for the gated commit. The owner's `formai-build` creates `compile_v*` to start the builds.

## Publishing the wiki

`.github/workflows/wiki.yml` publishes `.docs/wiki/` to the GitHub wiki when the folder changes on `main`, or when the workflow is run by hand. The wiki must have one page created by hand once before the first publish. The same publish by hand:

```bash
git clone https://github.com/nodemode-dev/formfabric.wiki.git /tmp/formfabric.wiki
cp .docs/wiki/*.md /tmp/formfabric.wiki/
git -C /tmp/formfabric.wiki add -A
git -C /tmp/formfabric.wiki commit -m "Publish wiki"
git -C /tmp/formfabric.wiki push
```

The commit identity rule above applies to the wiki repository too.
