#!/usr/bin/env bash
# Review test Phase 7, attempt 10 (PR #25, signing secrets only on main and version tags):
# mutation probes for scripts/signing.test.mjs. Each probe unpacks the current commit
# (git archive) into a temporary directory, changes one workflow there (the repository itself
# stays untouched) and expects the test to fail ("caught"); "MISSED" means it still passes.
# Run from the repository root: bash review-tests/phase-7-attempt-10.sh
set -uo pipefail
root=$(git rev-parse --show-toplevel)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

probe() { # name, python snippet that edits files relative to the copy (cwd)
  local name=$1 edit=$2 dir="$tmp/$RANDOM$RANDOM"
  mkdir -p "$dir" && git -C "$root" archive HEAD | tar -x -C "$dir"
  (cd "$dir" && python3 -c "$edit")
  if (cd "$dir" && node --test scripts/signing.test.mjs >/dev/null 2>&1); then
    echo "MISSED  $name"
  else
    echo "caught  $name"
  fi
}

R=.github/workflows/release.yml
T=.github/workflows/testbuild.yml
G="(github.ref == 'refs/heads/main' || startsWith(github.ref, 'refs/tags/v'))"
W="on: workflow_dispatch\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo\n        env:\n"

probe "unchanged copy (must be MISSED, i.e. pass)" "pass"
probe "release.yml: guard removed (old expression)" "
p='$R'; s=open(p).read(); s=s.replace(\"$G && secrets.LATINUM_SIGN_PASSWORD || ''\", 'secrets.LATINUM_SIGN_PASSWORD'); open(p,'w').write(s)"
probe "release.yml: && after the guard slipped to ||" "
p='$R'; s=open(p).read(); s=s.replace(\"$G && secrets.LATINUM_SIGN_PFX_BASE64\", \"$G || secrets.LATINUM_SIGN_PFX_BASE64\"); open(p,'w').write(s)"
probe "release.yml: guard widened (|| github.event_name == 'workflow_dispatch')" "
p='$R'; s=open(p).read(); s=s.replace(\"startsWith(github.ref, 'refs/tags/v'))\", \"startsWith(github.ref, 'refs/tags/v') || github.event_name == 'workflow_dispatch')\"); open(p,'w').write(s)"
probe "testbuild.yml: guard dev -> feature" "
p='$T'; s=open(p).read(); s=s.replace(\"refs/heads/dev' && secrets.LATINUM_SIGN_PASSWORD\", \"refs/heads/feature' && secrets.LATINUM_SIGN_PASSWORD\"); open(p,'w').write(s)"
probe "ci.yml reads secrets.LATINUM_SIGN_PASSWORD" "
p='.github/workflows/ci.yml'; s=open(p).read(); s+='\n# \${{ secrets.LATINUM_SIGN_PASSWORD }}\n'; open(p,'w').write(s)"
probe "new workflow other.yml reads secrets.LATINUM_SIGN_PASSWORD" "
open('.github/workflows/other.yml','w').write('$W          X: \${{ secrets.LATINUM_SIGN_PASSWORD }}\n')"
probe "new workflow other.yaml reads secrets.LATINUM_SIGN_PASSWORD" "
open('.github/workflows/other.yaml','w').write('$W          X: \${{ secrets.LATINUM_SIGN_PASSWORD }}\n')"
echo "-- documented limits (not part of the accidental-run threat model):"
probe "new workflow reads secrets.latinum_sign_password (lower case)" "
open('.github/workflows/other.yml','w').write('$W          X: \${{ secrets.latinum_sign_password }}\n')"
probe "new workflow dumps toJSON(secrets)" "
open('.github/workflows/other.yml','w').write('$W          X: \${{ toJSON(secrets) }}\n')"
