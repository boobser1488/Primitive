#!/usr/bin/env bash
# Pictures of every screen the style sheet governs, at the three window
# shapes the owner plays on, into $1 (default: shots/ui), in English and
# Russian. See `ui::snapshot::style_audit_snapshot` and `ui/style.rs`.
#
#   tools/checks/ui_audit.sh /c/Users/Admin/Downloads/primitive-shots/ui/after
set -euo pipefail
out="${1:-shots/ui}"
run() {
  local name="$1" size="$2" touch="$3"
  mkdir -p "$out/$name"
  if [ "$touch" = 1 ]; then export PRIMITIVE_TOUCH_UI=1; else unset PRIMITIVE_TOUCH_UI; fi
  UI_SNAPSHOT_SIZE="$size" UI_SNAPSHOT_DIR="$out/$name" \
    cargo test -q -p primitive_client --lib style_audit_snapshot -- --ignored --nocapture >/dev/null
}
run desktop_1920x1080 1920x1080 0
run touch_1280x720 1280x720 1
run touch_2400x1080 2400x1080 1
echo "wrote $out"
