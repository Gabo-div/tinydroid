#!/bin/bash
# snapshot.sh <tinydroid binary> <image>: the state of a device gets a name and comes back, there or on another device (host/src/unix/snapshot.rs).
set -o pipefail; B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); N=0; F=0; D=(); P=$((20000 + RANDOM % 9000)); ADB=$(realpath "$(command -v "${ADB:-adb}")")
export TOOLS=${TOOLS:-$HOME/tinydroid-tools} HOME=$T ANDROID_ADB_SERVER_PORT=$((P + 9)); trap '"$ADB" kill-server; kill -9 ${D[@]}; wait ${D[@]} 2> /dev/null; rm -rf $T' EXIT
ok() { if eval "$2"; then N=$((N + 1)); else F=$((F + 1)); echo "FAILED: $1"; tail -6 $T/log$Q | cut -c1-200; fi; }
now() { echo $(($(date +%s%N) / 1000000)); }
# wait until something is so, for so many s
till() { local e=$(($(now) + $1 * 1000)); shift; until eval "$1"; do [ $(now) -gt $e ] && return 1; sleep .1; done; }
# with its exit code. Nobody connects again: whoever was connected stays so
adb() { timeout 60 "$ADB" -s 127.0.0.1:$((P + Q)) "$@" 2>&1 | tr -d '\r'; }
front() { [ "$(adb shell pidof id.tinydroid.$1)" = 4321 ]; }
has() { adb shell pm list packages | grep -qx package:id.tinydroid.$1; }
hello() { adb shell am start -n id.tinydroid.hello/.MainActivity > /dev/null; till 20 "front hello"; }
note() { adb shell "run-as id.tinydroid.hello sh -c 'mkdir -p files; echo $1 > files/note'; settings put global mine $1"; }
notes() { echo $(adb shell "run-as id.tinydroid.hello cat files/note; settings get global mine"); }
id() { adb shell settings get secure android_id; }
# the device with this number, in this folder
device() { Q=$1; "$B" --sys $I --data $T/$2 --serve $((P + Q + 1)) --adb $((P + Q)) --log 4 > $T/log$Q 2>&1 & D+=($!); till 20 '"$ADB" connect 127.0.0.1:$((P + Q)) | grep -q "^connected"' && till 20 "front home"; }

H=target/hello.apk; [ -f $H ] && [ -z "$(find tests/hello -newer $H -type f)" ] || bash tests/apk.sh tests/hello $H > /dev/null; O=target/dev.apk; [ -f $O ] || { O=$T/dev.apk; bash tests/apk.sh tests/dev $O > /dev/null; }
mkdir -p $T/one/data/app $T/two; cp $H $T/one/data/app/; ln -s $T/one/snapshots $T/two/snapshots
ok "a device" "device 0 one"; one=$(id)
ok "there is none at first" '[ -z "$(adb shell snapshot list)" ]'
hello; note first; adb shell setprop debug.mine yes; u=$(adb shell cat /proc/uptime | cut -d. -f1)
ok "a state gets a name" 'adb shell snapshot save first | grep -q "^saved first, "'
ok "the home screen is there, on the same device" 'till 9 "front home" && [ "$(adb shell getprop debug.mine)" = yes ] && [ $(adb shell cat /proc/uptime | cut -d. -f1) -ge $u ]'
ok "it is in the list" '[ "$(adb shell snapshot list)" = first ]'

note second; adb install $O > /dev/null; adb uninstall id.tinydroid.hello > /dev/null; adb shell settings put global other 1
ok "another state" '! has hello && has dev && adb shell snapshot save second > /dev/null && [ "$(adb shell snapshot list | xargs)" = "first second" ]'
ok "the one from before comes back" '[ "$(adb shell snapshot load first)" = "loaded first" ]'
ok "with the apps from then" 'has hello && ! has dev'
ok "and with what they and the device had" '[ "$(notes)" = "first first" ] && [ "$(adb shell settings get global other)" = null ]'
ok "as if somebody had just switched it on" '[ -z "$(adb shell getprop debug.mine)" ] && [ $(adb shell cat /proc/uptime | cut -d. -f1) -lt 20 ]'
ok "its apps open" hello

for w in "load nothing" "delete nothing" "save ../first" "save .first" "load ../../one" "save" "load first second" ""; do ok "no snapshot $w" '! adb shell "snapshot $w" > /dev/null'; done
ok "and the app in front stays there" "sleep 1; front hello"
ok "nobody in the device gets to see a state" '! adb shell ls / | grep -q snapshots && ! adb shell ls /snapshots > /dev/null && ! adb shell cat /snapshots/first/data/system/prefs > /dev/null'
adb shell snapshot load second > /dev/null
ok "and another one" '! has hello && has dev && [ "$(id)" = "$one" ]'
adb shell am instrument -w id.tinydroid.dev/.Tests > $T/tests & W=$!; till 20 "front dev"
ok "tests are not disturbed" '! adb shell snapshot save third > $T/said && grep -q "tests are running" $T/said && wait $W && grep -q "^Tests run: 6,  Failures: 1" $T/tests'

ok "another device with the same folder of states" "device 2 two && ! has hello"; two=$(id)
ok "takes one of them on" 'adb shell snapshot load first > /dev/null && has hello && [ "$(notes)" = "first first" ] && hello'
ok "and stays the one it is" 'adb shell input keyevent HOME && till 9 "front home" && [ -n "$two" ] && [ "$two" != "$one" ] && [ "$(id)" = "$two" ]'
ok "a state goes" 'adb shell snapshot delete first && [ "$(adb shell snapshot list)" = second ] && [ "$(ls -A $T/one/snapshots)" = second ]'
Q=0; ok "for both of them" '[ "$(adb shell snapshot list)" = second ]'
echo "$N ok, $F failed"; [ $F = 0 ]
