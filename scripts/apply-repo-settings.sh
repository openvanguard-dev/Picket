#!/usr/bin/env bash
# Applies Picket's GitHub repository settings, security features and rulesets.
# Safe to run again: it updates rulesets in place by name.
#
#   ./scripts/apply-repo-settings.sh [owner/repo]     # default openvanguard-dev/Picket
#
# Needs `gh` logged in as a repository admin. Rulesets on a private repository need a
# paid plan, so run this right after the repository is made public.
set -euo pipefail
REPO="${1:-openvanguard-dev/Picket}"
api() { gh api -H "Accept: application/vnd.github+json" "$@"; }

echo "== Repository settings"
# Squash merges only, so main stays one commit per pull request; tidy up merged branches.
api -X PATCH "repos/$REPO" --input - >/dev/null <<'JSON'
{
  "has_issues": true,
  "has_discussions": true,
  "has_wiki": false,
  "has_projects": false,
  "allow_squash_merge": true,
  "allow_merge_commit": false,
  "allow_rebase_merge": false,
  "allow_auto_merge": true,
  "delete_branch_on_merge": true,
  "allow_update_branch": true,
  "squash_merge_commit_title": "PR_TITLE",
  "squash_merge_commit_message": "PR_BODY",
  "web_commit_signoff_required": false,
  "security_and_analysis": {
    "secret_scanning": { "status": "enabled" },
    "secret_scanning_push_protection": { "status": "enabled" }
  }
}
JSON

echo "== Security features"
api -X PUT "repos/$REPO/private-vulnerability-reporting" >/dev/null   # SECURITY.md links to it
api -X PUT "repos/$REPO/vulnerability-alerts" >/dev/null              # Dependabot alerts
api -X PUT "repos/$REPO/automated-security-fixes" >/dev/null          # Dependabot security PRs

echo "== Actions"
# Workflows get a read-only token unless they ask for more; they can't approve pull requests.
api -X PUT "repos/$REPO/actions/permissions/workflow" --input - >/dev/null <<'JSON'
{ "default_workflow_permissions": "read", "can_approve_pull_request_reviews": false }
JSON

upsert_ruleset() {
  local name="$1" body="$2" id
  id=$(api "repos/$REPO/rulesets" --jq ".[] | select(.name == \"$name\") | .id" || true)
  if [[ -n "$id" ]]; then
    api -X PUT "repos/$REPO/rulesets/$id" --input - >/dev/null <<<"$body"; echo "updated ruleset: $name"
  else
    api -X POST "repos/$REPO/rulesets" --input - >/dev/null <<<"$body"; echo "created ruleset: $name"
  fi
}

echo "== Rulesets"
# main: changes arrive only through a reviewed pull request with green CI. Repository admins
# may bypass through a pull request only (needed while there is a single maintainer, who
# can't approve their own pull request). Never force-pushed or deleted.
upsert_ruleset "main" "$(cat <<'JSON'
{
  "name": "main",
  "target": "branch",
  "enforcement": "active",
  "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
  "bypass_actors": [ { "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "pull_request" } ],
  "rules": [
    { "type": "deletion" },
    { "type": "non_fast_forward" },
    { "type": "required_linear_history" },
    { "type": "pull_request", "parameters": {
        "required_approving_review_count": 1,
        "require_code_owner_review": true,
        "dismiss_stale_reviews_on_push": true,
        "require_last_push_approval": true,
        "required_review_thread_resolution": true,
        "allowed_merge_methods": ["squash"]
    } },
    { "type": "required_status_checks", "parameters": {
        "strict_required_status_checks_policy": true,
        "required_status_checks": [
          { "context": "Rust crates (macos-latest)", "integration_id": 15368 },
          { "context": "Rust crates (ubuntu-latest)", "integration_id": 15368 },
          { "context": "Tray app (macOS)", "integration_id": 15368 },
          { "context": "Dependency audit", "integration_id": 15368 }
        ]
    } }
  ]
}
JSON
)"

# Release tags (v*) start the signed release build, so only admins may create, move or delete them.
upsert_ruleset "release tags" "$(cat <<'JSON'
{
  "name": "release tags",
  "target": "tag",
  "enforcement": "active",
  "conditions": { "ref_name": { "include": ["refs/tags/v*"], "exclude": [] } },
  "bypass_actors": [ { "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always" } ],
  "rules": [ { "type": "creation" }, { "type": "update" }, { "type": "deletion" } ]
}
JSON
)"

echo "== Labels used by the issue templates"
gh label create triage   --repo "$REPO" --force --color FBCA04 --description "Needs a maintainer to look" >/dev/null
gh label create protocol --repo "$REPO" --force --color 245AB0 --description "Wire protocol or agent adapter" >/dev/null

echo "Done. Review at https://github.com/$REPO/settings/rules"
