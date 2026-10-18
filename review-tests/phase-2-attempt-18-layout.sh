#!/usr/bin/env bash
# Review phase 2, attempt 18: measures the launcher layout in headless Edge (fresh temporary
# profile, only 127.0.0.1) with a limited work area (`avail`, what `launcher_resize` answers).
# Copies phase-2-attempt-18-layout.ts and phase-2-attempt-16-layout.html to ui/preview/, starts
# the preview Vite server, renders each scenario and prints the measurements; stops the server
# and removes the copies afterwards.
# Run from the repository root in Git Bash: bash review-tests/phase-2-attempt-18-layout.sh
set -u
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/.." && pwd)
edge="/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
cp "$here/phase-2-attempt-18-layout.ts" "$repo/ui/preview/launcher-layout.ts"
cp "$here/phase-2-attempt-16-layout.html" "$repo/ui/preview/launcher-layout.html"
cleanup() {
  if [ -n "${vite:-}" ]; then
    kill "$vite" 2>/dev/null
    # npx starts node as a child; make sure nothing keeps port 5174.
    pid=$(netstat -ano 2>/dev/null | grep '127.0.0.1:5174 *0.0.0.0:0' | awk '{print $5}' | head -1)
    [ -n "$pid" ] && taskkill //F //T //PID "$pid" > /dev/null 2>&1
  fi
  rm -f "$repo/ui/preview/launcher-layout.ts" "$repo/ui/preview/launcher-layout.html"
  [ -n "${profile:-}" ] && rm -rf "$profile"
}
trap cleanup EXIT
(cd "$repo/ui" && exec npx vite --config preview/vite.preview.config.ts) > /dev/null 2>&1 &
vite=$!
for _ in $(seq 1 60); do
  curl -s -o /dev/null http://127.0.0.1:5174/preview/launcher-layout.html && break
  sleep 0.5
done
profile=$(mktemp -d)
measure() { # <window width> <query string>
  "$edge" --headless=new --disable-gpu --no-first-run --user-data-dir="$(cygpath -w "$profile")" \
    --window-size="$1,2400" --virtual-time-budget=10000 --dump-dom \
    "http://127.0.0.1:5174/preview/launcher-layout.html?$2" 2>/dev/null |
    sed -n 's/.*<pre id="measure">\(.*\)<\/pre>.*/\1/p' | sed 's/&quot;/"/g'
}
while read -r width query; do
  [ -z "$width" ] && continue
  echo "== width=$width $query"
  measure "$width" "$query"
done <<'EOF'
1000 avail=693&rows=12&n=1&lines=200&status=1
1000 avail=1040&rows=20&n=20&lines=200&status=1
1000 avail=693&rows=8&n=1&lines=0&status=1&ai=1
1000 avail=693&rows=12&n=1&lines=0&status=1&ai=1
1000 avail=1040&rows=20&n=1&lines=0&status=1&ai=1
1000 avail=400&rows=12&n=1&lines=0&status=1&ai=1
1000 avail=300&rows=12&n=1&lines=0&status=1&ai=1
1000 avail=693&rows=12&n=1&lines=0&status=1&ai=1&answer=1
1000 avail=693&rows=12&n=3&lines=200&status=1&ai=1&back=1
1000 avail=1400&rows=12&n=1&lines=200&status=1&avail2=693
1000 avail=693&rows=12&n=1&lines=200&status=1&avail2=1400
1000 avail=1040&rows=20&n=1&lines=0&status=1&ai=1&avail2=693
1000 avail=693&rows=12&n=0&lines=0&status=1
1000 avail=0&rows=12&n=1&lines=0&status=1&ai=1
EOF
