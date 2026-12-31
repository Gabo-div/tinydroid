#!/bin/bash
# stuck.sh <tinydroid binary> <image>: a device that stands still begins anew by itself (host/src/unix/watch.rs), and one that has only waited goes on.
# A pipe that nobody else opens makes it stand still: whoever opens that waits for ever, and here that is the one thread that does everything.
B=$(realpath "$1"); I=$(realpath "$2"); cd "$(dirname "$0")/.."; T=$(mktemp -d); N=0; F=0; P=$((20000 + RANDOM % 9000)); ADB=$(realpath "$(command -v "${ADB:-adb}")")
export TOOLS=${TOOLS:-$HOME/tinydroid-tools} HOME=$T ANDROID_ADB_SERVER_PORT=$((P + 2)); trap '"$ADB" kill-server; kill -CONT $C; kill -9 $D $C; wait $D $C 2> /dev/null; rm -rf $T' EXIT
ok() { if eval "$2"; then N=$((N + 1)); else F=$((F + 1)); echo "FAILED: $1"; tail -6 $T/log | cut -c1-200; fi; }
now() { echo $(($(date +%s%N) / 1000000)); }
# wait until something is so, for so many s
till() { local e=$(($(now) + $1 * 1000)); shift; until eval "$1"; do [ $(now) -gt $e ] && return 1; sleep .2; done; }
adb() { timeout 5 "$ADB" -s 127.0.0.1:$P "$@" 2> /dev/null | tr -d '\r'; }
# is this app in front? (Whoever was connected to a device that has begun anew has to come again)
front() { timeout 5 "$ADB" connect 127.0.0.1:$P > /dev/null; [ "$(adb shell pidof id.tinydroid.$1)" = 4321 ]; }
# how often it has begun, and not gone over to another app
begun() { [ "$(grep -c '^http://localhost' $T/log)" = $1 ]; }
hello() { adb shell am start -n id.tinydroid.hello/.MainActivity > /dev/null; till 20 "front hello"; }
stands() { adb shell cat /sdcard/pipe > /dev/null & }
up() { adb shell cat /proc/uptime | cut -d. -f1; }
# the place where a toast lies: 0 dark, 2 light
dot() { timeout 5 "$ADB" -s 127.0.0.1:$P exec-out screencap | python3 -I -c 'import struct, sys; d = sys.stdin.buffer.read(); print(sum(d[16 + (1070 * struct.unpack("<I", d[:4])[0] + 360) * 4:][:3]) // 256)'; }

H=target/hello.apk; [ -f $H ] && [ -z "$(find tests/hello -newer $H -type f)" ] || bash tests/apk.sh tests/hello $H > /dev/null; mkdir -p $T/d/data/app $T/d/storage/emulated/0; cp $H $T/d/data/app/; mkfifo $T/d/storage/emulated/0/pipe $T/out
cat $T/out > $T/log & C=$!; TINYDROID_PATIENCE=4 "$B" --sys $I --data $T/d --serve $((P + 1)) --adb $P --log 4 > $T/out 2>&1 & D=$!
ok "a device" "till 20 'front home' && begun 1"; adb shell setprop debug.mine yes

stands; ok "the home screen is there again" "till 20 'begun 2 && front home'"
ok "and so is the page" "curl -s -m 5 -o /dev/null http://localhost:$((P + 1))/"
ok "the log says where it stood" "grep -A9 'no turn of the device for 4 seconds, at' $T/log | grep -q 'tinydroid(+0x'"
hello; sleep 6; u=$(up)
stands; ok "an app that has run for a while is there again" "till 20 'begun 3 && front hello'"
ok "and somebody says what has happened" "till 5 '[ \"\$(dot)\" = 0 ]'"
ok "it is the same device: what was set, and since when it runs" "[ \"\$(adb shell getprop debug.mine)\" = yes ] && [ -n '$u' ] && [ \$(up) -ge $((u + 4)) ] && kill -0 $D"
adb shell input keyevent HOME; till 9 "front home"; hello; stands
ok "one that has only begun gives way to the home screen" "till 20 'begun 4 && front home'"

hello; sleep 6; ok "who has nothing to do does not stand still" "begun 4 && front hello"
kill -STOP $D; sleep 6; kill -CONT $D; sleep 6; ok "and neither does one that was stopped" "begun 4 && front hello"
# it waits for whoever reads what it says, and would wait for him again
kill -STOP $C; adb shell 'for i in $(seq 900); do log -p e -t Fill "$i 0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789"; done' > /dev/null; sleep 6
ok "(nobody can say anything)" "! front hello"
kill -CONT $C; ok "one whose output was stopped goes on" "till 9 'grep -q \"Fill.* 900 0123\" $T/log' && sleep 6 && begun 4 && front hello"
echo "$N ok, $F failed"; [ $F = 0 ]
