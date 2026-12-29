<!-- Translation of repository-admin.ko.md. If the two differ, repository-admin.ko.md wins. Edit repository-admin.ko.md first, then retranslate only the changed items here. -->
# Repository administration guide

**English** | [한국어](repository-admin.ko.md)

A guide for whoever looks after this repository's automatic reviews, dependency updates and GitHub settings. For how to change and release the plugins, see the [development guide](development.md).

## What runs automatically
| Name | When | What it does |
|---|---|---|
| `claude-pr-review` | When a draft pull request is marked ready for review, or when a pull request that is not a draft is opened or gets new commits | Reviews each pull request only once, against [`REVIEW.md`](../REVIEW.md). On a pull request that already has its review, the check passes right away |
| `claude-mention` | When the repository owner writes `@claude` in a comment | Answers a question or reviews again |
| Dependabot version updates | On the 1st of each month | Opens pull requests that update dependencies to newly released versions |
| Dependabot security updates | When a vulnerability in a dependency becomes known | Opens a pull request that updates the dependency to a fixed version |

`claude-pr-review` is defined in [`claude-code-review.yml`](../.github/workflows/claude-code-review.yml), `claude-mention` in [`claude-mention.yml`](../.github/workflows/claude-mention.yml), and version updates in [`dependabot.yml`](../.github/dependabot.yml). Security updates are turned on in the repository settings. Do not merge the two workflows into one file: every comment on a line of code would then add a skipped `claude-pr-review` check, and the required check could appear to have passed before the review is finished.

## Claude reviews
### Using them
- Open a pull request as a draft, and mark it ready for review once you want it reviewed. The review is finished once the summary comment appears.
- Commits pushed after the review are not reviewed again automatically. To have them reviewed, comment `@claude review`.
- Claude only reads the code and does not run tests. Whoever opens the pull request runs the checks listed under 'Checks' in the development guide.

### Setting up
1. Install the [Claude GitHub app](https://github.com/apps/claude) on this repository. The permission to post comments comes from this app.
2. Create a subscription OAuth token with `claude setup-token` and register it as a secret named `CLAUDE_CODE_OAUTH_TOKEN`. Runs started by Dependabot cannot read Actions secrets, so register it under the same name as a Dependabot secret too.

   ```
   gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo RookImS/rookims-plugins
   gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo RookImS/rookims-plugins --app dependabot
   ```

3. Once the workflow is on `main`, check on another pull request that the summary comment appears. Only then make `claude-pr-review` a required status check (see 'GitHub settings'). If you require it while authentication does not work, no pull request can be merged.

Reviews use the subscription allowance of whoever created the token.

### Behaviour to be aware of
- **Pull requests that change the review workflow are not reviewed automatically.** The Claude app issues a token only when the workflow file being run is the same as the one on `main`. This keeps anyone from using the app's permissions by editing the workflow in a pull request. `claude-pr-review` fails on a pull request that changes `claude-code-review.yml`, so a person has to review it and bypass the required check to merge it.
- **Pull requests from forks are skipped.** Runs from forks receive no secrets, and the action that runs the reviews (`claude-code-action`) does not handle pull requests from forks either. Mentioning `@claude` there gets no answer.
- **A skipped job counts as passing a required check.** Pull requests from forks and Dependabot's updates to GitHub Actions can be merged without a Claude review, so a person reviews them.
- **Run logs are public.** Turning on the action's `show_full_output` would leave everything Claude read in the log, so keep it off.

## Dependency updates
- Version updates only take versions that have been out for at least 7 days. Minor and patch updates are grouped into one pull request, and each major update gets its own.
- Claude cannot review updates to GitHub Actions, because they change the review workflow file. A person checks the release notes and the changed SHA, then merges. After merging, check that the next pull request gets its review.
- Claude reviews the other dependency updates following 'Dependency update pull requests' in `REVIEW.md`. Before merging, run the checks listed under 'Checks' in the development guide.
- If code has to be fixed, do not commit to the Dependabot branch; open a new pull request that carries the update and the fix together. Once someone commits to its branch, Dependabot stops updating that pull request.
- Actions pinned by commit SHA get no vulnerability alerts. That is why the monthly version updates should not be put off.
- When you add a plugin that has a package manifest, add an entry for its directory to `dependabot.yml`.

## GitHub settings
Anyone can fork a public repository, open pull requests and comment, and the code in this repository runs on the computers where its plugins are installed. The settings therefore aim to keep outsiders from running workflows and to protect the branches that are released from careless changes.

| Where (under Settings) | Setting | Why |
|---|---|---|
| Actions → General | Allow only GitHub's own actions, `anthropics/claude-code-action@*` and `oven-sh/setup-bun@*` | This keeps unreviewed actions from running. `claude-code-action` uses `setup-bun` internally |
| Actions → General | Require actions to be pinned to a full commit SHA | A tag can be moved to another commit |
| Actions → General | Require approval before workflows run on any outside contributor's pull request from a fork | By default, workflows run without approval for anyone who has contributed before |
| Actions → General | Keep the workflow token's default permission at read, and do not let it approve pull requests | Each job declares the write permissions it needs |
| Advanced Security | Turn on Dependabot alerts and security updates | When a vulnerability becomes known, Dependabot opens a pull request that fixes it |
| Advanced Security | Turn on private vulnerability reporting | Whoever finds a vulnerability can report it privately instead of in a public issue |
| Advanced Security | Keep secret scanning and push protection on | Commits that contain secrets are stopped before they are pushed |
| Rules → Rulesets, `main` | Allow changes only through pull requests, merged by squash or rebase. Require all conversations to be resolved before merging, and make `claude-pr-review` a required status check. Block force pushes and deletion, and let administrators bypass the rules only in pull requests | This keeps a pull request from being merged before its review is finished, and findings from being overlooked. The bypass is for pull requests that change the workflow |
| Rules → Rulesets, `release` | Block force pushes and deletion | Installed copies are fetched from this branch, so its history must not change |
| General | Delete branches automatically once merged | Finished working branches do not pile up |

Merge methods are limited in the rules for `main` rather than for the whole repository, because merging `main` into `release` needs merge commits to be available.

## Troubleshooting
| Symptom | What to check |
|---|---|
| `claude-pr-review` fails with `Claude 리뷰 없음` | If the review step's log has `Skipping action due to workflow validation`, the pull request changed the workflow (see 'Behaviour to be aware of'). Otherwise, check whether the token has expired, or whether the usage limit or the turn limit (`--max-turns`) was exceeded |
| The review step fails because it gets no app token | Whether the Claude app is installed on this repository |
| Authentication fails only on Dependabot's pull requests | Whether the token is registered as a Dependabot secret too |
| `@claude` gets no answer | Whether the comment came from the owner's account, whether the pull request is from a fork, and, for a comment on a line of code, whether the pull request changed `claude-mention.yml` |
