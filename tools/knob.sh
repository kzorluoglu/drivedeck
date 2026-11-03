#!/bin/bash
# Simulates the controller of the car (rotary knob with push directions, centre press, back) from the keyboard
# of this computer and sends the keys to the box over adb. Watch the result with tools/box.sh screen.
#
#   tools/knob.sh
#
# Keys:
#   a / d            turn the knob left / right (focus to the previous / next element)
#   arrow keys       push the knob up / down / left / right
#   space or enter   press the knob (short)
#   l                press the knob long (pins an app, starts the assistant in "hold1" mode)
#   b or backspace   back
#   v                voice key of the car (assistant)
#   + / -            volume
#   q                quit
#
# What the real Mercedes knob sends is not measured yet (adb shell getevent -lt in the car). Until then turning
# is TAB / Shift+TAB, the focus order of the interface; change TURN_LEFT / TURN_RIGHT below once it is known.
set -euo pipefail
cd "$(dirname "$0")/.."

S=$(tools/box.sh connect | awk '{print $3}')
[ -n "$S" ] || exit 1

TURN_LEFT="keycombination 59 61"   # Shift+TAB
TURN_RIGHT="keyevent 61"          # TAB

# one adb shell stays open, every key is one line on its input, so there is no start-up delay per key
exec 3> >(adb -s "$S" shell >/dev/null 2>&1)
send() { echo "input keyevent $*" >&3; }
sendraw() { echo "input $*" >&3; }

draw() {
  clear
  cat <<'EOF'
        DriveDeck knob

             [ up ]
     [left] ( knob ) [right]       a  <- turn ->  d
             [down]

   space = press    l = long press    b = back
   v = voice        + / - = volume    q = quit
EOF
  echo
  echo "   last: $1"
}

draw "-"
while true; do
  IFS= read -rsn1 key
  if [ "$key" = $'\e' ]; then
    read -rsn2 -t 0.01 rest || true
    key="$key$rest"
  fi
  case "$key" in
    a) sendraw $TURN_LEFT; draw "turn left" ;;
    d) sendraw $TURN_RIGHT; draw "turn right" ;;
    $'\e[A') send 19; draw "push up" ;;
    $'\e[B') send 20; draw "push down" ;;
    $'\e[D') send 21; draw "push left" ;;
    $'\e[C') send 22; draw "push right" ;;
    " "|"") send 23; draw "press" ;;
    l) send --longpress 23; draw "long press" ;;
    b|$'\x7f') send 4; draw "back" ;;
    v) send 231; draw "voice" ;;
    +) send 24; draw "volume up" ;;
    -) send 25; draw "volume down" ;;
    q) clear; exit 0 ;;
  esac
done
