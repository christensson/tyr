# CI checks for tyr: GitLab and GitHub

Pipelines to adapt for the checks of the [compliance guide](compliance-guide.md#ci-checks).
What each check shows, and why, is in the guide; this page is the setup. No release is
published yet ([Releases](validation.md#releases)): the download below fails until then. Until
then, build tyr in the job (`cargo install --path crates/tyr` in a checkout of tyr) in place of
the download and the self-test's comparison, and keep the two gates.

Both pipelines:

- read the pinned release from `.tyr-version` (one line, `X.Y.Z`) and check the download
  against the release's `SHA256SUMS`;
- run `tyr self-test` and compare its digest with the release's `RESULTS` (on every run,
  since the images below are not pinned; see the next list);
- gate on `tyr check --strict --require-externals --unscanned` and `tyr coverage --strict`;
- post `tyr report --base` on a change review, and replace that comment on every push
  (they find it by its first line, `<!-- tyr-report -->`);
- make `tyr report --strict --since` on a baseline tag (`v*`), and fail unless it is clean and green;
- write to `.evidence/`, which `.git/info/exclude` hides from git, so that tyr does not
  read it and a report on a change does not list the results in it among the files with items or events
  changed outside of items. Changes in files without any, such as code, that report does not mention.

Neither pipeline runs your tests, so neither gates on their results. Where your tests write
events ([Events](guide/events.md)), add to the job that has their files:

- `tyr events --strict RESULTS…` as a gate on every pipeline that runs the tests. Where
  several runs write a file each, name in the model what makes them different
  ([`expect_each`](guide/events.md#a-result-in-each-run)) and judge all files together in one
  job after theirs: a run that stopped or never came then fails it, and a file alone does too.
  Without `expect_each` all files together do not show it ([KI-13](known-issues.md)): check
  first that each expected file is there, and judge each alone with `--strict` (what a run
  leaves to others is said by the model's [`out_of_scope`
  rules](guide/events.md#out-of-scope-of-a-run)), then all together;
- `--events 'RESULTS/*.log'` (quoted; repeat it for more paths) to both `tyr report --since`
  lines (the baseline's), and `and .verdict.events.ok` to its `jq` expression. As those lines
  have `--strict`, it is the verdict of `tyr events --strict`: the events are readable and of
  this commit, and every outcome and status passes or is excused.

To judge the results of a release again later, give both commands `--head TAG`
([Judging a version](guide/events.md#judging-a-version-that-was-released)); the job needs that tag's
commit (`git fetch --depth 1 origin tag TAG`).

Before you rely on one:

- **Pin the image.** `debian:stable-slim` and `ubuntu-latest` move. Use your own image by
  digest, with tyr installed in it, once the pipeline works; the self-test on every run is
  what notices a change until then. With a pinned image, run the self-test only when
  `.tyr-version` or the image changes (GitLab `rules: changes:`, GitHub `paths:`), and
  archive its last report with each baseline.
- **Run the self-test as an ordinary user.** As root one case cannot be built (a path that
  cannot be read), it is listed as not run, and the digest then differs from the release's.
  The GitLab job below runs it as `nobody` for that reason.
- **Submodules in private repositories** need access: on GitLab, allow this project in each
  input project's job token allowlist; on GitHub, give `actions/checkout` a token that can
  read them. A job without one ends with exit status 2 and `this project needs the project ID`
  when the model takes definitions from it, and `tyr projects` lists what is missing; a project
  that is only linked to is a warning, an error with `--require-externals`.
- **Clone a project from another repository at the version you need.** Where the model names it
  (`version: v2.0`, [which version of it](guide/several-projects.md#which-version-of-it)),
  `--require-externals` fails for any other copy. A shallow clone must hold that tag:
  `git clone --depth 1 --branch v2.0 URL`. To compare with the base's version as well
  (`tyr report --base`), clone with the whole history; so too for what a merge
  [did not keep](guide/review-and-history.md#after-a-merge) (`tyr diff --commit HEAD`).
- **Where test results are kept in the tag**, the run's commit is the one before it, which a clone
  of depth 1 lacks: `events-other-commit` then says that it is no commit of this repository. Use
  `--depth 2` (one more for each commit of results), or tag the commit that was tested.
- **Pin third-party actions by commit**, not by tag, where your security rules ask for it.

## GitLab CI

The comment needs a project access token with the `api` scope and the Reporter role, in
the masked variable `TYR_REPORT_TOKEN` (`CI_JOB_TOKEN` cannot write notes). Everyone who
can push a branch can read it: give it no more than that role.

```yaml
workflow:
  rules:
    - if: $CI_PIPELINE_SOURCE == "merge_request_event"
    - if: $CI_COMMIT_TAG =~ /^v/           # the baseline tags
    - if: $CI_COMMIT_BRANCH == $CI_DEFAULT_BRANCH

.tyr:
  image: debian:stable-slim                # pin by digest
  variables:
    GIT_DEPTH: "0"                         # full history: suspect links name their version
    GIT_SUBMODULE_STRATEGY: recursive      # the pinned input projects
    REL: https://github.com/christensson/tyr/releases/download
  before_script:
    - apt-get update -qq && apt-get install -y -qq ca-certificates curl git jq
    - |
      V=$(cat .tyr-version); A="tyr-$V-x86_64-linux-musl"
      (cd /tmp &&
       curl -fsSLO "$REL/v$V/$A.tar.gz" && curl -fsSLO "$REL/v$V/SHA256SUMS" &&
       curl -fsSLO "$REL/v$V/RESULTS" &&
       sha256sum -c SHA256SUMS --ignore-missing &&
       tar -xzf "$A.tar.gz" && install "$A/tyr" /usr/local/bin/tyr)
    - tyr --version
    - mkdir -p .evidence && echo .evidence/ >> .git/info/exclude
    # The self-test, as an ordinary user; its digest must be the release's.
    - install -d -o nobody /tmp/self-test
    - runuser -u nobody -- tyr self-test --out /tmp/self-test
    - cp /tmp/self-test/tyr-self-test-* .evidence/
    - grep -qxF "$(jq -r '.results.target + " " + .results_sha256' .evidence/tyr-self-test-*.json)" /tmp/RESULTS
    # - tyr self-test --cases acceptance > .evidence/team-cases.md   # your own cases

tyr-check:                                 # the gate
  extends: .tyr
  script:
    - tyr check --strict --require-externals --unscanned --stamp
    - tyr coverage --stamp --format json > .evidence/coverage.json
    - tyr coverage --strict --stamp          # fails on a missing link that is no known gap
  artifacts:
    when: always
    paths: [.evidence/]

tyr-report:                                # the merge request's comment
  extends: .tyr
  rules:
    - if: $CI_PIPELINE_SOURCE == "merge_request_event"
  script:
    # A merged results pipeline checks out the merge with the target: compare with the
    # target's head. Otherwise with the merge base.
    - BASE="${CI_MERGE_REQUEST_TARGET_BRANCH_SHA:-$CI_MERGE_REQUEST_DIFF_BASE_SHA}"
    - tyr report --strict --base "$BASE" --out .evidence/tyr-report.md
    - tyr report --strict --base "$BASE" --out .evidence/tyr-report.json
    - tyr report --strict --base "$BASE" --limit 25 --out .evidence/comment.md
    - '[ "$(wc -c < .evidence/comment.md)" -lt 900000 ] || tyr report --strict --base "$BASE" --summary --out .evidence/comment.md'
    - |
      api="$CI_API_V4_URL/projects/$CI_PROJECT_ID/merge_requests/$CI_MERGE_REQUEST_IID/notes"
      auth="PRIVATE-TOKEN: $TYR_REPORT_TOKEN"
      id=$(curl -sf -H "$auth" "$api?per_page=100&sort=desc" \
           | jq -r '[.[] | select(.body | startswith("<!-- tyr-report -->"))][0].id // empty')
      jq -Rs '{body: .}' .evidence/comment.md > /tmp/note.json
      if [ -n "$id" ]; then
        curl -sf -X PUT -H "$auth" -H 'Content-Type: application/json' --data-binary @/tmp/note.json "$api/$id"
      else
        curl -sf -X POST -H "$auth" -H 'Content-Type: application/json' --data-binary @/tmp/note.json "$api"
      fi
  artifacts:
    when: always
    expose_as: tyr report
    paths: [.evidence/tyr-report.md, .evidence/tyr-report.json]

tyr-baseline:                              # the evidence of a baseline tag
  extends: .tyr
  rules:
    - if: $CI_COMMIT_TAG =~ /^v/
  script:
    - PREVIOUS=$(git describe --tags --match 'v*' --abbrev=0 "$CI_COMMIT_TAG^" 2>/dev/null || true)   # the last baseline
    - tyr report --strict ${PREVIOUS:+--since "$PREVIOUS"} --out .evidence/baseline-report.md
    - tyr report --strict ${PREVIOUS:+--since "$PREVIOUS"} --out .evidence/baseline-report.json
    # A baseline's own record says: made from the commit as it is, and every gate met.
    - jq -e '.manifest.vcs.dirty == false and .verdict.check.ok and .verdict.coverage.ok and .verdict.suspect == 0 and .verdict.unreviewed == 0' .evidence/baseline-report.json
    - tyr known-gaps --strict          # leave out if a release may have known gaps
  artifacts:
    expire_in: never                       # the reports and the self-test report
    paths: [.evidence/]
```

## GitHub Actions

The comment is written only for branches of this repository: a fork's token cannot write.
The step summary shows the report either way. Artifacts expire (90 days by default), so the
last job attaches a baseline's evidence to its release.

```yaml
name: requirements
on:
  pull_request:
  push:
    branches: [main]
    tags: ["v*"]                  # the baseline tags
defaults:
  run:
    shell: bash                   # with pipefail
jobs:
  tyr:
    runs-on: ubuntu-latest        # pin the image
    permissions:
      contents: read
      pull-requests: write        # the report comment
    env:
      REL: https://github.com/christensson/tyr/releases/download
    steps:
      - uses: actions/checkout@v5
        with:
          fetch-depth: 0          # full history: suspect links name their version
          submodules: recursive   # the pinned input projects
      - name: Install the pinned tyr
        run: |
          V=$(cat .tyr-version); A="tyr-$V-x86_64-linux-musl"
          cd "$RUNNER_TEMP"
          curl -fsSLO "$REL/v$V/$A.tar.gz"
          curl -fsSLO "$REL/v$V/SHA256SUMS"
          curl -fsSLO "$REL/v$V/RESULTS"
          sha256sum -c SHA256SUMS --ignore-missing
          tar -xzf "$A.tar.gz" && sudo install "$A/tyr" /usr/local/bin/tyr
          tyr --version
          mkdir -p "$GITHUB_WORKSPACE/.evidence" && echo .evidence/ >> "$GITHUB_WORKSPACE/.git/info/exclude"
      - name: Self-test, its digest the release's
        run: |
          tyr self-test --out .evidence
          grep -qxF "$(jq -r '.results.target + " " + .results_sha256' .evidence/tyr-self-test-*.json)" "$RUNNER_TEMP/RESULTS"
      - name: The gate
        run: |
          tyr check --strict --require-externals --unscanned --stamp
          tyr coverage --stamp --format json > .evidence/coverage.json
          tyr coverage --strict --stamp          # fails on a missing link that is no known gap
      - name: Report of the pull request
        if: github.event_name == 'pull_request'
        env:
          GH_TOKEN: ${{ github.token }}
          PR: ${{ github.event.pull_request.number }}
        run: |
          BASE=$(git merge-base "origin/$GITHUB_BASE_REF" HEAD)
          tyr report --strict --base "$BASE" --out .evidence/tyr-report.md
          tyr report --strict --base "$BASE" --out .evidence/tyr-report.json
          tyr report --strict --base "$BASE" --limit 25 --out .evidence/comment.md
          [ "$(wc -c < .evidence/comment.md)" -lt 60000 ] || tyr report --strict --base "$BASE" --summary --out .evidence/comment.md
          cat .evidence/comment.md >> "$GITHUB_STEP_SUMMARY"
          if [ "${{ github.event.pull_request.head.repo.full_name }}" = "$GITHUB_REPOSITORY" ]; then
            id=$(gh api "repos/$GITHUB_REPOSITORY/issues/$PR/comments" --paginate \
                 --jq '.[] | select(.body | startswith("<!-- tyr-report -->")) | .id' | head -n 1)
            if [ -n "$id" ]; then
              gh api -X PATCH "repos/$GITHUB_REPOSITORY/issues/comments/$id" -F body=@.evidence/comment.md
            else
              gh api "repos/$GITHUB_REPOSITORY/issues/$PR/comments" -F body=@.evidence/comment.md
            fi
          fi
      - name: Report of the baseline
        if: github.ref_type == 'tag'
        run: |
          PREVIOUS=$(git describe --tags --match 'v*' --abbrev=0 "$GITHUB_REF_NAME^" 2>/dev/null || true)   # the last baseline
          tyr report --strict ${PREVIOUS:+--since "$PREVIOUS"} --out .evidence/baseline-report.md
          tyr report --strict ${PREVIOUS:+--since "$PREVIOUS"} --out .evidence/baseline-report.json
          # A baseline's own record says: made from the commit as it is, and every gate met.
          jq -e '.manifest.vcs.dirty == false and .verdict.check.ok and .verdict.coverage.ok and .verdict.suspect == 0 and .verdict.unreviewed == 0' .evidence/baseline-report.json
          tyr known-gaps --strict          # leave out if a release may have known gaps
      - if: always()
        uses: actions/upload-artifact@v7
        with:
          name: requirements-evidence
          path: .evidence/
          include-hidden-files: true

  keep:                           # a baseline's evidence stays with its release
    if: github.ref_type == 'tag'
    needs: tyr
    runs-on: ubuntu-latest
    permissions:
      contents: write
    steps:
      - uses: actions/download-artifact@v8
        with:
          name: requirements-evidence
          path: evidence
      - env:
          GH_TOKEN: ${{ github.token }}
        run: gh release create "$GITHUB_REF_NAME" --repo "$GITHUB_REPOSITORY" --verify-tag --title "$GITHUB_REF_NAME" --notes "Baseline evidence" evidence/*
```

## A hook before each commit

The gate in CI is the one that counts. A git hook finds a broken link sooner, on your own computer.
`tyr check` reads the files as they stand in your folder, not as they are staged: with a broken file
staged and mended since, but not staged again, it says `ok` and the broken one is committed. So the hook
writes what is staged into a temporary folder and checks that. Save it as `.git/hooks/pre-commit` and make
it executable (`chmod +x .git/hooks/pre-commit`):

```sh
#!/bin/sh
# Refuse a commit whose staged files fail `tyr check`.
tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
git checkout-index --all --ignore-skip-worktree-bits --prefix="$tmp/" || exit 1
# Git names this repository to its hooks, which the copy is not.
unset $(git rev-parse --local-env-vars)
cd "$tmp" || exit 1
tyr check
```

- It refuses what `tyr check` fails on, errors; with `tyr check --strict` warnings too. `git commit
  --no-verify` goes past it.
- Where the project is in a subfolder of the repository, go there: `cd "$tmp/path/to/project"`.
- Another project outside of the repository that the model finds by a relative `path:` isn't found from the
  temporary folder, nor is one in a submodule, which the copy leaves out: links into it are then not
  checked, which is a warning, and a model that takes definitions from it can't be read, which refuses
  every commit. Say where it is: put `top=$PWD` before the `cd`, and
  `tyr check --project-path demo/lib="$top/../lib"` at the end. One without a `path:` in the
  model, which your own `tyr-projects.yml` has, is found.
- `--ignore-skip-worktree-bits` also writes the files a sparse checkout leaves out of your folder; an
  older Git that doesn't know it says so: leave it away there.
- Git for Windows runs hooks with a shell of its own; this one has not been tried there.

## After setting it up

- Make the check job a required check
  ([host settings](compliance-guide.md#host-settings)).
- Try each path once: a change that breaks a link must fail the gate, a changed
  requirement must show in the comment, and a tag must give a baseline report.
- Keep a baseline's evidence outside the host too, beside the export of the approvals
  ([A16](compliance-guide.md#ci-and-baselines)).
- The comment's size limits differ (GitHub 65,536 characters, GitLab 1,000,000): `--limit`
  and the `--summary` fallback keep it under them; the full report is the artifact.
- Other hosts run the same commands, find the comment by its first line and replace it:
  Gitea and Forgejo (Actions close to GitHub's), Bitbucket Pipelines, Azure DevOps.
