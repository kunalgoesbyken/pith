#!/usr/bin/env bash
set -euo pipefail

repo=${GITHUB_REPOSITORY:?}
sha=${GITHUB_SHA:?}
required=${REQUIRED_WORKFLOWS:-"CI Linux macOS"}
wait_seconds=${WAIT_SECONDS:-3000}
missing_seconds=${MISSING_SECONDS:-300}
apps_file=${APPS_WORKFLOW:-apps.yml}
apps_max_age_days=${APPS_MAX_AGE_DAYS:-8}

trusted='select(.event != "pull_request" and .event != "pull_request_target" and .head_repository.full_name == .repository.full_name)'

state_of() {
  jq -r --arg name "$1" '
    [.workflow_runs[] | '"$trusted"' | select(.name == $name)] as $runs
    | if ($runs | length) == 0 then "missing"
      elif any($runs[]; .conclusion == "success") then "ok"
      elif any($runs[]; .status != "completed") then "wait"
      else "failed" end' <<<"$runs_json"
}

while true; do
  runs_json=$(gh api "repos/$repo/actions/runs?head_sha=$sha&per_page=100")
  pending=0
  for name in $required; do
    state=$(state_of "$name")
    echo "$name on $sha: $state"
    case "$state" in
      ok) ;;
      failed) echo "::error::$name has no green run on $sha"; exit 1 ;;
      missing) if [ "$SECONDS" -ge "$missing_seconds" ]; then echo "::error::$name never ran on $sha, so tag a commit that is on master"; exit 1; fi; pending=1 ;;
      wait) pending=1 ;;
    esac
  done
  [ "$pending" -eq 0 ] && break
  if [ "$SECONDS" -ge "$wait_seconds" ]; then echo "::error::checks on $sha did not finish in time"; exit 1; fi
  sleep 30
done

apps=$(gh api "repos/$repo/actions/workflows/$apps_file/runs?branch=master&status=completed&per_page=30" \
  --jq '[.workflow_runs[] | '"$trusted"' | select(.conclusion == "success" or .conclusion == "failure")] | first // empty | [.conclusion, .updated_at, .html_url] | @tsv')
if [ -z "$apps" ]; then echo "::error::no finished Apps run on master"; exit 1; fi
IFS=$'\t' read -r conclusion updated url <<<"$apps"
age_days=$(( ($(date +%s) - $(date -d "$updated" +%s)) / 86400 ))
echo "last Apps run on master: $conclusion, $age_days days old, $url"
[ "$conclusion" = success ] || { echo "::error::the last Apps run on master is red: $url"; exit 1; }
[ "$age_days" -le "$apps_max_age_days" ] || { echo "::error::the last green Apps run on master is $age_days days old (limit $apps_max_age_days): $url"; exit 1; }
