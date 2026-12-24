# GitHub Branch Protection Checklist (`main`)

Apply these settings in GitHub under **Repository → Settings** to enforce Atrivona's Phase 0 governance rules on `main`.

## 1. General Merge & Branch Settings (**Settings → General → Pull Requests**)
- [ ] Disable **Allow merge commits**
- [ ] Enable **Allow squash merging** (Squash and merge only)
- [ ] Disable **Allow rebase merging**
- [ ] Enable **Automatically delete head branches**

## 2. Branch Protection / Ruleset for `main` (**Settings → Branches** or **Settings → Rules → Rulesets**)
Target branch: `main`

- [ ] **Require a pull request before merging**
  - Require approvals (at least 1 when collaborating; optionally require review from Code Owners)
  - Dismiss stale pull request approvals when new commits are pushed
- [ ] **Require status checks to pass before merging**
  - Enable **Require branches to be up to date before merging**
  - Add required status checks:
    - `backend-check`
    - `frontend-check`
    - `openapi-drift`
    - `docker-build`
- [ ] **Block force pushes** (Do not allow force pushes)
- [ ] **Block deletions** (Do not allow deletions of `main`)
- [ ] **Restrict bypasses / include administrators** (Recommended so rules apply consistently)
