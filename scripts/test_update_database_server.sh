#!/usr/bin/env bash
# Runs update_database_server.sh in a container like the database server: Ubuntu
# 22.04 with SurrealDB 2.6.5 and data. A stand-in for systemctl runs the unit.
# Needs Docker.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [ "${1:-}" != inside ]; then
    # Docker keeps this image, so only the first run waits for the packages.
    docker build -q -t blog-database-server-test - >/dev/null <<'DOCKERFILE'
FROM ubuntu:22.04
RUN apt="apt-get -qq -o Acquire::Retries=5 -o Acquire::http::Timeout=15"; \
    $apt update && $apt install -y curl ca-certificates iproute2 jq
DOCKERFILE
    # SYS_PTRACE lets root see which process has a port, as it can on a server
    exec docker run --rm --cap-add SYS_PTRACE -v "$PWD:/repo:ro" blog-database-server-test \
        bash /repo/scripts/test_update_database_server.sh inside
fi

cd /
mkdir -p /served/master/scripts /archive /etc/surrealdb /var/lib/surrealdb /usr/local/sbin
cp /repo/scripts/install_surrealdb.sh /served/master/scripts/
tar -czf /archive/master --transform 's,^,blog-master/,' -C /repo migrations scripts
export REPOSITORY=file:///served ARCHIVE=file:///archive DOWNLOADS=file:///downloads
new=$(sed -n 's/^VERSION=//p' /repo/scripts/install_surrealdb.sh)
fetch() {
    mkdir -p "/downloads/v$1"
    curl -fsSL --retry 5 --retry-all-errors --max-time 120 -o "/downloads/v$1/surreal-v$1.linux-amd64.tgz" \
        "https://download.surrealdb.com/v$1/surreal-v$1.linux-amd64.tgz"
}
fetch "$new" &
fetch 2.6.5
wait $!

# start, stop and restart the last ExecStart of the unit
cat >/usr/local/bin/systemctl <<'SH'
#!/usr/bin/env bash
unit=/etc/systemd/system/surrealdb.service
stop() {
    pkill -x surreal || pkill -f '^/usr/local/bin/surreal' || true
    while pgrep -f '^/usr/local/bin/surreal' >/dev/null; do sleep 0.2; done
}
case "$*" in
    "cat surrealdb") cat "$unit" ;;
    "restart surrealdb")
        stop
        set -a; . /etc/surrealdb/env; set +a
        command=$(sed -e ':a' -e '/\\$/N; s/\\\n/ /; ta' "$unit" | sed -n 's/^ExecStart=//p')
        setsid runuser -u surrealdb -- $command >>/tmp/server.log 2>&1 </dev/null &
        ;;
    *) echo "$*" >>/tmp/systemctl.log ;;
esac
SH
chmod +x /usr/local/bin/systemctl

useradd -r -s /bin/false surrealdb
chown surrealdb:surrealdb /var/lib/surrealdb
# With a character that a shell and a URL would trip over
password='a+b/c=d'
printf 'SURREAL_PASS=%s\nSURREAL_USER=root\n' "$password" >/etc/surrealdb/env
tar -xzf /downloads/v2.6.5/surreal-v2.6.5.linux-amd64.tgz -C /usr/local/bin surreal
cat >/etc/systemd/system/surrealdb.service <<'UNIT'
[Service]
ExecStart=/usr/local/bin/surreal start \
  --bind 127.0.0.1:8000 \
  --log warn \
  surrealkv:///var/lib/surrealdb/data.db
UNIT
systemctl restart surrealdb

wait_for() {
    for _ in $(seq 60); do
        if [ "$(curl -fs http://127.0.0.1:8000/version)" = "surrealdb-$1" ]; then return; fi
        sleep 0.5
    done
    echo "error: SurrealDB $1 is not running" >&2
    tail -20 /tmp/server.log >&2
    exit 1
}
sql() {
    curl -fsS -u "root:$password" -H 'Accept: application/json' -H 'Surreal-NS: production' \
        -H 'Surreal-DB: blog' --data-binary "$1" http://127.0.0.1:8000/sql |
        jq -ce 'if all(.[]; .status == "OK") then map(.result) else error(tostring) end'
}
update() { bash /repo/scripts/update_database_server.sh "$@"; }
posts='SELECT id, title, body, slug, created_at, updated_at FROM post ORDER BY id'

wait_for 2.6.5
sql 'DEFINE NAMESPACE production; USE NS production; DEFINE DATABASE blog;' >/dev/null
sql "DEFINE TABLE author SCHEMAFULL;
DEFINE FIELD name ON author TYPE string;
DEFINE FIELD email ON author TYPE string ASSERT string::is::email(\$value);
DEFINE TABLE post SCHEMALESS;
CREATE author:ada SET name = 'Ada', email = 'ada@example.com';
CREATE post:old SET title = 'Zoë \"quoted\"', summary = 'S', body = 'string::is::email stays', tags = [],
    author = author:ada, slug = 'old', is_published = true, total_views = 3, show_cta = false,
    created_at = d'2020-01-01T00:00:00Z', updated_at = d'2020-02-02T00:00:00Z';" >/dev/null
before=$(sql "$posts")

echo "--- install tries the update and changes nothing"
update install master
wait_for 2.6.5
test -x /usr/local/sbin/update-surrealdb
grep -q 'enable --now update-surrealdb.timer' /tmp/systemctl.log
test ! -e "/var/lib/surrealdb/data-$new"

echo "--- a branch without the file is left alone"
update run empty

echo "--- a version that does not start is rolled back"
unit=/etc/systemd/system/surrealdb.service
cp "$unit" /tmp/unit
cp /usr/local/bin/systemctl /tmp/systemctl
# shellcheck disable=SC2016 # for the other script to expand
sed -i 's|^        setsid|        case $command in *surreal-[0-9]*) command=/bin/false ;; esac\n&|' /usr/local/bin/systemctl
if START_SECONDS=5 update run; then exit 1; fi
cp /tmp/systemctl /usr/local/bin/systemctl
wait_for 2.6.5
cmp "$unit" /tmp/unit
[ "$(sql "$posts")" = "$before" ]
if update run; then exit 1; fi # it does not try the same version again
rm "/var/lib/update-surrealdb/failed-$new"

echo "--- the update keeps the data"
update run
wait_for "$new"
if [ "$(sql "$posts")" != "$before" ]; then
    echo "error: the posts are now $(sql "$posts"), not $before" >&2
    exit 1
fi
update run | grep -q 'as master asks'

echo "--- it survives a restart, and another login is not dropped"
systemctl restart surrealdb
wait_for "$new"
sql "DEFINE USER other ON ROOT PASSWORD 'x' ROLES VIEWER" >/dev/null
# The same file under another number: it gets far enough to look at the logins
mkdir /downloads/v9.0.0
cp "/downloads/v$new/surreal-v$new.linux-amd64.tgz" /downloads/v9.0.0/surreal-v9.0.0.linux-amd64.tgz
sed -i 's/^VERSION=.*/VERSION=9.0.0/' /served/master/scripts/install_surrealdb.sh
if update run 2>/tmp/refused; then exit 1; fi
grep 'root logins would be lost: other' /tmp/refused
echo "The database server updates itself and keeps its data"
