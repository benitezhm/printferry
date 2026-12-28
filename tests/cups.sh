#!/bin/sh
root=$PWD
mkdir -p target
set -eu
d=$(mktemp -d "$root/target/cups.XXXXXX")
cd "$d"
mkdir spool temp cache state
cat > files.conf <<END
ServerRoot $d
RequestRoot $d/spool
TempDir $d/temp
CacheDir $d/cache
StateDir $d/state
AccessLog /dev/null
PageLog /dev/null
ErrorLog stderr
FileDevice Yes
END
cat > cupsd.conf <<END
Listen 127.0.0.1:18631
Browsing Off
WebInterface No
DefaultAuthType None
<Location />
Order allow,deny
Allow localhost
</Location>
END
export PF_NULL_QUEUE=PrintFerryTest$$
cat > printers.conf <<END
<Printer $PF_NULL_QUEUE>
DeviceURI file:/dev/null
State Idle
Accepting Yes
Shared No
</Printer>
<Printer ${PF_NULL_QUEUE}Stopped>
DeviceURI file:/dev/null
State Stopped
Accepting No
Shared No
</Printer>
END
/usr/sbin/cupsd -f -c "$d/cupsd.conf" -s "$d/files.conf" &
pid=$!
trap 'kill "$pid"' EXIT
sleep 1
kill -0 "$pid"
cd "$root"
cargo test --locked --lib isolated_cups -- --ignored
