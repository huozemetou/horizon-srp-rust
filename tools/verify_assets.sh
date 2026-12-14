#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TMP1="$(mktemp)"
TMP2="$(mktemp)"
TMP3="$(mktemp)"
cleanup() { rm -f "$TMP1" "$TMP2" "$TMP3"; }
trap cleanup EXIT

if ! python3 tools/asset_manifest.py --check >"$TMP1" 2>&1; then
  cat "$TMP1" >&2
  echo "ASSETS CHECK FAIL: asset_manifest.py --check" >&2
  exit 1
fi

if ! python3 horizon-native-mods/srp_core/tools/convert_assets.py --check >"$TMP2" 2>&1; then
  cat "$TMP2" >&2
  echo "ASSETS CHECK FAIL: convert_assets.py --check" >&2
  exit 1
fi

TMP3="$(mktemp)"
cleanup() { rm -f "$TMP1" "$TMP2" "$TMP3"; }

if ! python3 tools/verify_resourcepack.py --check >"$TMP3" 2>&1; then
  cat "$TMP3" >&2
  echo "ASSETS CHECK FAIL: verify_resourcepack.py --check" >&2
  exit 1
fi

python3 - "$TMP1" "$TMP2" "$TMP3" <<'PY'
import json, re, sys
m = open(sys.argv[1]).read()
s = open(sys.argv[2]).read()
r = open(sys.argv[3]).read()
# extract last JSON object from each output
def last_json(text):
    i = text.find('{')
    if i < 0:
        return {}
    dec = json.JSONDecoder()
    obj, _ = dec.raw_decode(text, i)
    return obj
mj = last_json(m)
sj = last_json(s)
rj = last_json(r)
m_sum = mj.get('summary') or mj.get('asset_manifest', {}).get('summary', {})
s_tot = sj.get('totals',{})
r_tot = rj.get('totals',{})
print('ASSETS CHECK PASS')
print('manifest totals: ' + json.dumps({
    'blocks': m_sum.get('blocks'),
    'items': m_sum.get('items'),
    'sound_events': m_sum.get('sound_events'),
    'sound_ogg_refs': m_sum.get('sound_ogg_refs'),
    'staged_converted_files': m_sum.get('staged_converted_files'),
    'rows': m_sum.get('rows'),
}, sort_keys=True))
print('sound totals: ' + json.dumps(s_tot, sort_keys=True))
print('resourcepack totals: ' + json.dumps(r_tot, sort_keys=True))
PY
