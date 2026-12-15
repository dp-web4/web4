#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Copyright (C) 2026 Metalinxx Inc.
#
# A throwaway chapter hub to build a front end against (see CLIENTS.md).
#
# It starts a fresh hub in a temporary directory, seeds the example chapter, has a co-lead's
# assistant publish the example front page with dates near today, and prints what a client needs:
# the hub's address and one co-lead's chapter link token.
#
# This is a DEMO posture: an explicit empty passphrase, made-up people, local ports. Do not copy it
# into a real deployment.
#
#   HUB=/path/to/hub ./demo-hub.sh        (default: `hub` on PATH)
#   PORT=18780 ADMIN_PORT=18782           (the public and operator ports)
#
# The hub keeps running. Stop it with:  kill $(cat <dir>/hub.pid)
set -euo pipefail

HUB="${HUB:-hub}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PORT="${PORT:-18780}"
ADMIN_PORT="${ADMIN_PORT:-18782}"
BASE="http://127.0.0.1:$PORT"

if ! command -v "$HUB" >/dev/null 2>&1 && [ ! -x "$HUB" ]; then
    echo "error: '$HUB' is not executable or on PATH; set HUB=/absolute/path/to/hub" >&2
    exit 1
fi

ROOT="$(mktemp -d /tmp/chapter-demo.XXXXXX)"
CHAPTER="$ROOT/chapter"
export HUB_PASSPHRASE=""

"$HUB" gen-lct "$ROOT/sovereign.json" >/dev/null
"$HUB" init "AI Collective Portland" --sovereign-lct "$ROOT/sovereign.json" --hub-dir "$CHAPTER" >/dev/null
"$HUB" set-law "$CHAPTER" "$HERE/../starter-law.yaml" >/dev/null

HUB_PUBLIC_BASE_URL="$BASE" HUB_CHAPTER_UTC_OFFSET="${HUB_CHAPTER_UTC_OFFSET:--08:00}" \
    nohup "$HUB" serve "$CHAPTER" --port "$PORT" --admin-port "$ADMIN_PORT" > "$ROOT/serve.log" 2>&1 &
echo $! > "$ROOT/hub.pid"

ready=0
for ((i=0; i<80; i++)); do
    if curl -fsS "$BASE/app/v1/openapi.json" >/dev/null 2>&1; then ready=1; break; fi
    sleep 0.25
done
if [ "$ready" -ne 1 ]; then
    echo "error: the hub did not become ready at $BASE" >&2
    tail -n 20 "$ROOT/serve.log" >&2 || true
    exit 1
fi

# People and committees. Nobody is emailed: no carrier is running.
python3 "$HERE/seed.py" --chapter "$HERE/example-chapter.json" --admin "http://127.0.0.1:$ADMIN_PORT" --links \
    > "$ROOT/seed.txt"

# One co-lead's chapter link. Its last part is the token a client sends as a bearer.
LEAD="$(grep -o "$BASE/h/[^ ]*" "$ROOT/seed.txt" | head -n 1)"
[ -n "$LEAD" ] || { echo "error: the seed printed no chapter link" >&2; exit 1; }
TOKEN="${LEAD##*/h/}"

# The co-lead gives the front page to an assistant, and the assistant publishes the example page.
curl -fsS -X POST "$LEAD/maintainers/add" --data-urlencode "label=Demo assistant" -o "$ROOT/appoint.html"
ASSISTANT="$(grep -o "$BASE/a/[A-Za-z0-9._-]*" "$ROOT/appoint.html" | head -n 1)"
[ -n "$ASSISTANT" ] || { echo "error: no assistant link on the co-lead's page" >&2; exit 1; }
python3 - "$HERE/page-maintainer/page.example.json" "$ROOT/page.json" <<'EOF'
import datetime, json, sys
page = json.load(open(sys.argv[1]))
today = datetime.date.today()
soon, later, before = (today + datetime.timedelta(days=d) for d in (10, 19, -20))
day = lambda d: d.strftime("%a %b ") + str(d.day)
page["next"] = [
    {"title": "Winter demo night", "when": day(soon) + ", 6pm", "where": "Downtown Portland",
     "note": "Five-minute demos from local builders.", "link": "https://lu.ma/example-event"},
    {"title": "Agents study group", "when": day(later) + ", 5:30pm", "where": "SE Portland",
     "note": "Bring a laptop."},
]
page["recent"] = [{"title": "Hack for Humanity", "when": day(before),
                   "note": "70+ signed up for a day of building together."}]
json.dump(page, open(sys.argv[2], "w"))
EOF
curl -fsS -X POST "$ASSISTANT/page" -H 'content-type: application/json' --data-binary "@$ROOT/page.json" \
    -o "$ROOT/published.json"

cat <<EOF
The demo chapter hub is running.

  directory   $ROOT
  front page  $BASE/
  contract    $BASE/app/v1/openapi.json
  operator    http://127.0.0.1:$ADMIN_PORT/
  a co-lead   $LEAD
  token       $TOKEN

Try:
  curl -s $BASE/app/v1/chapter
  curl -s -H "Authorization: Bearer $TOKEN" $BASE/app/v1/me

Stop it:  kill \$(cat $ROOT/hub.pid)
EOF
