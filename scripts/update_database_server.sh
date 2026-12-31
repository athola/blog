#!/usr/bin/env bash
# Keeps SurrealDB on its server at the version this project uses.
#
#   update_database_server.sh install [BRANCH]  set up once: try the update with
#                                               the live data, then check master
#                                               every five minutes
#   update_database_server.sh check [BRANCH]    try the update, change nothing
#   update_database_server.sh run               update if master asks for it
#
# Runs as root on the database server, which fetches everything itself: nothing
# has to connect to it. The new version gets a copy of the data, beside the
# running database. Only when every table has as many rows as before does the
# service move to the copy. The old data stays, and the service goes back to it
# if the new version does not start.
set -euo pipefail

REPOSITORY=${REPOSITORY:-https://raw.githubusercontent.com/athola/blog}
ARCHIVE=${ARCHIVE:-https://codeload.github.com/athola/blog/tar.gz/refs/heads}
DOWNLOADS=${DOWNLOADS:-https://download.surrealdb.com}
START_SECONDS=${START_SECONDS:-60}
UNIT=/etc/systemd/system/surrealdb.service
LOGIN=/etc/surrealdb/env
DATA=/var/lib/surrealdb
# The service can write to DATA, so nothing root relies on is kept there.
STATE=/var/lib/update-surrealdb
SELF=/usr/local/sbin/update-surrealdb
TRIAL=127.0.0.1:8001

mode=${1:-}
branch=${2:-master}

fail() {
    echo "error: $*" >&2
    exit 1
}

case $mode in
    install | check | run) ;;
    *) fail "usage: $0 install|check|run [BRANCH]" ;;
esac
[ "$(id -u)" = 0 ] || fail "run this as root"

# --- Which version is wanted, and which one runs?

work=$(mktemp -d)
trial=
# shellcheck disable=SC2317 # the trap calls it
cleanup() {
    if [ -n "$trial" ]; then
        kill "$trial" 2>/dev/null || true
        wait "$trial" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

curl -fsSL --retry 3 --max-time 60 -o "$work/pin" \
    "$REPOSITORY/$branch/scripts/install_surrealdb.sh" || {
    [ "$mode" = run ] || fail "$branch has no scripts/install_surrealdb.sh"
    echo "$branch does not name a SurrealDB version yet"
    exit 0
}
version=$(sed -nE 's/^VERSION=([0-9]+\.[0-9]+\.[0-9]+)$/\1/p' "$work/pin")
checksum=$(sed -nE 's/^SHA256=([0-9a-f]{64})$/\1/p' "$work/pin")
[[ -n $version && -n $checksum ]] || fail "can't read the version in install_surrealdb.sh"

# The last ExecStart counts. It can span several lines.
start=$(systemctl cat surrealdb | sed -e ':a' -e '/\\$/N; s/\\\n/ /; ta' |
    sed -n 's/^ExecStart=//p' | tail -1)
bind=$(sed -nE 's/.*(--bind|-b)[ =]+([^ ]+).*/\2/p' <<<"$start")
live=127.0.0.1:${bind##*:}
[ -n "$bind" ] || { bind=127.0.0.1:8000 live=$bind; }

running=$(curl -fsS --max-time 10 "http://$live/version") || fail "the database does not answer on $live"
running=${running#surrealdb-}
[[ $running =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "unexpected version $running"
install -d -m 700 "$STATE"

enable_timer() {
    install -m 755 "$0" "$SELF"
    cat >/etc/systemd/system/update-surrealdb.service <<UNIT
[Unit]
Description=Update SurrealDB to the version the blog uses
After=network-online.target surrealdb.service
Wants=network-online.target
[Service]
Type=oneshot
ExecStart=$SELF run
UNIT
    cat >/etc/systemd/system/update-surrealdb.timer <<UNIT
[Unit]
Description=Look for a new SurrealDB version every five minutes
[Timer]
OnBootSec=5min
OnUnitInactiveSec=5min
[Install]
WantedBy=timers.target
UNIT
    systemctl daemon-reload
    systemctl enable --now update-surrealdb.timer
    echo "Set up. From now on this server follows the version on master."
}

if [ "$running" = "$version" ]; then
    echo "SurrealDB $version is running, as $branch asks"
    [ "$mode" != install ] || enable_timer
    exit 0
fi
echo "SurrealDB $running is running and $branch asks for $version"

# A version that failed after the switch cost some downtime. Not every five minutes.
failed="$STATE/failed-$version"
if [ "$mode" = run ] && [ -e "$failed" ]; then
    fail "$version failed before. To try again, delete $failed"
fi

# --- Fetch the new version

if ! command -v jq >/dev/null; then
    [ "$mode" = install ] || fail "jq is missing"
    apt-get update -qq && apt-get install -y -qq jq >/dev/null
fi

# systemd reads this file, not a shell, so don't run it as one.
login_value() { sed -nE "s/^$1=//p" "$LOGIN" | tail -1 | sed -E "s/^([\"'])(.*)\1\$/\2/"; }
user=$(login_value SURREAL_USER)
pass=$(login_value SURREAL_PASS)
[[ -n $user && -n $pass ]] || fail "$LOGIN needs SURREAL_USER and SURREAL_PASS"
id surrealdb >/dev/null || fail "there is no user surrealdb"

curl -fsSL --retry 3 --max-time 600 -o "$work/surreal.tgz" \
    "$DOWNLOADS/v$version/surreal-v$version.linux-amd64.tgz"
echo "$checksum  $work/surreal.tgz" | sha256sum --check --quiet
tar -xzf "$work/surreal.tgz" -C "$work" surreal
new="/usr/local/bin/surreal-$version"
install -m 755 "$work/surreal" "$new"
"$new" version >/dev/null || fail "SurrealDB $version does not run on this system"

curl -fsSL --retry 3 --max-time 300 -o "$work/blog.tgz" "$ARCHIVE/$branch"
mkdir "$work/blog"
tar -xzf "$work/blog.tgz" -C "$work/blog" --strip-components=1 --no-same-owner
chmod -R go+rX "$work"
umask 077

# --- Copy the data

# Usage: sql HOST:PORT NAMESPACE DATABASE STATEMENTS. Prints the results.
# The login goes through a file, because everybody can read the arguments.
LOGIN_TEXT="$user:$pass" jq -rn '"user = " + (env.LOGIN_TEXT | tojson)' >"$work/login"
sql() {
    local headers=(-H 'Accept: application/json')
    [ -z "$2" ] || headers+=(-H "Surreal-NS: $2" -H "Surreal-DB: $3")
    curl -fsS --max-time 60 -K "$work/login" "${headers[@]}" --data-binary "$4" "http://$1/sql" |
        jq -ce 'if all(.[]; .status == "OK") then map(.result) else error("a statement failed") end'
}

# "namespace database" for each database. Fails for a name that would need quotes.
databases() {
    local namespace names
    for namespace in $(sql "$1" "" "" 'INFO FOR ROOT' | jq -r '.[0].namespaces | keys[]'); do
        names=$(sql "$1" "" "" "USE NS \`$namespace\`; INFO FOR NS" | jq -r '.[1].databases | keys[]')
        for name in $names; do
            [[ $namespace/$name =~ ^[A-Za-z0-9_-]+/[A-Za-z0-9_-]+$ ]] || fail "unexpected database name $name"
            echo "$namespace $name"
        done
    done
}

# Rows in each table, a line for each.
count_rows() {
    local table
    for table in $(sql "$1" "$2" "$3" 'INFO FOR DB' | jq -r '.[0].tables | keys[]'); do
        echo "$2/$3 $table $(sql "$1" "$2" "$3" "SELECT count() FROM \`$table\` GROUP ALL" | jq '.[0][0].count // 0')"
    done
}

# An export holds one database, without the logins above it.
others=$(sql "$live" "" "" 'INFO FOR ROOT' | jq -r --arg user "$user" '.[0].users | keys - [$user] | .[]')
[ -z "$others" ] || fail "these root logins would be lost: $others"
for namespace in $(sql "$live" "" "" 'INFO FOR ROOT' | jq -r '.[0].namespaces | keys[]'); do
    others=$(sql "$live" "" "" "USE NS \`$namespace\`; INFO FOR NS" | jq -r '.[1].users | keys[]')
    [ -z "$others" ] || fail "these logins of namespace $namespace would be lost: $others"
done

list=$(databases "$live")
[ -n "$list" ] || fail "the running server has no database"

if [ -n "$(ss -Hltn "sport = :${TRIAL##*:}")" ]; then fail "port ${TRIAL##*:} is in use"; fi
copy="$DATA/data-$version"
[ "$mode" = run ] || copy="$work/data"
# Left over from an attempt that stopped before the switch, or that was rolled back.
if [ "$mode" = run ]; then
    # shellcheck disable=SC2016 # for the other shell to expand
    runuser -u surrealdb -- sh -c '[ ! -e "$1" ] || mv "$1" "$1.unused-$(date +%s)"; mkdir -m 700 "$1"' sh "$copy"
else
    install -d -o surrealdb -g surrealdb -m 700 "$copy"
fi
export SURREAL_USER="$user" SURREAL_PASS="$pass"
runuser -u surrealdb -- "$new" start --log warn --bind "$TRIAL" "surrealkv://$copy" &
trial=$!
for _ in $(seq 60); do
    if curl -fs --max-time 5 "http://$TRIAL/health"; then break; fi
    kill -0 "$trial" || fail "SurrealDB $version does not start"
    sleep 1
done
# The login goes there next, so make sure that it is this server that answers.
ss -Hltnp "sport = :${TRIAL##*:}" | grep -q "pid=$(pgrep -P "$trial")," ||
    fail "another program answers on $TRIAL"

while read -r namespace database; do
    echo "Copying $namespace/$database"
    count_rows "$live" "$namespace" "$database" >>"$work/before"
    curl -fsS --max-time 600 -K "$work/login" -H "Surreal-NS: $namespace" -H "Surreal-DB: $database" \
        -o "$work/export.surql" "http://$live/export"
    # 3.0 renamed string::is::email to string::is_email. Only the schema calls it.
    sed -i '/^DEFINE /s/string::is::/string::is_/g' "$work/export.surql"
    "$new" import --endpoint "http://$TRIAL" --namespace "$namespace" --database "$database" \
        "$work/export.surql" >/dev/null
    count_rows "$TRIAL" "$namespace" "$database" >>"$work/after"

    # The site applies these when it starts. Better to learn here that they fail.
    if grep -q "^$namespace/$database post " "$work/after"; then
        SURREAL_ADDRESS="http://$TRIAL" SURREAL_NS="$namespace" SURREAL_DB="$database" \
            SURREAL_ROOT_USER="$user" SURREAL_ROOT_PASS="$pass" \
            runuser -u surrealdb -- "$work/blog/scripts/apply_migrations.sh"
    fi
done <<<"$list"
cat "$work/before"
diff "$work/before" "$work/after" || fail "the copy does not have the same rows"
[ "$(awk '{ rows += $3 } END { print rows + 0 }' "$work/before")" -gt 0 ] || fail "the database is empty"
kill "$trial"
wait "$trial" || true
trial=

if [ "$mode" != run ]; then
    echo "The update to $version works with the live data. Nothing has changed yet."
    [ "$mode" != install ] || enable_timer
    exit 0
fi

# --- Switch

cp -a "$UNIT" "$STATE/surrealdb-$running.service"
cat >"$work/unit" <<UNIT
[Unit]
Description=SurrealDB Database
After=network.target
[Service]
Type=simple
User=surrealdb
Group=surrealdb
EnvironmentFile=$LOGIN
ExecStart=$new start --bind $bind --log info surrealkv://$copy
Restart=always
RestartSec=10
[Install]
WantedBy=multi-user.target
UNIT
install -m 644 "$work/unit" "$UNIT"
systemctl daemon-reload
systemctl restart surrealdb || true
for _ in $(seq "$START_SECONDS"); do
    answer=$(curl -fs --max-time 5 "http://$live/version" || true)
    if [ "$answer" = "surrealdb-$version" ] && sql "$live" "" "" 'INFO FOR ROOT' >/dev/null; then
        echo "SurrealDB $version is running. The data of $running is still there."
        exit 0
    fi
    sleep 1
done

echo "SurrealDB $version did not start, so going back to $running" >&2
touch "$failed"
cp -a "$STATE/surrealdb-$running.service" "$UNIT"
systemctl daemon-reload
systemctl restart surrealdb
exit 1
