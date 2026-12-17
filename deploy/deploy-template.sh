#!/bin/bash
set -Eeuo pipefail
umask 077
die(){ echo "$*" >&2; exit 1; }
[[ $EUID == 0 ]] || die 'Run as root'
cd /opt
base=https://downloads.example.invalid
app=/opt/newpc-example
service=newpc-example.service
unit=/etc/systemd/system/$service
secret=/etc/newpc-example.env
for path in "$app" "$unit" "$secret" /var/lib/newpc-example; do
  [[ ! -e $path ]] || die "Already exists, refusing to overwrite $path"
done
work=$(mktemp -d /root/newpc.XXXXXXXX)
echo "Backup directory: $work"
proxy=
for candidate in openresty nginx; do
  if systemctl is-active --quiet "$candidate" && command -v "$candidate" >/dev/null; then
    proxy=$candidate
    break
  fi
done
[[ -n $proxy ]] || die 'No native active nginx/openresty service. Check container or custom proxy configuration.'
"$proxy" -T > "$work/config" 2>"$work/test.log" || die 'Existing proxy config failed validation'
mapfile -t matches < <(awk '
/^# configuration file / { file=$4; sub(/:$/,"",file); next }
/^[[:space:]]*server_name[[:space:]]+downloads[.]example[.]invalid[[:space:]]*;/ {print file}
' "$work/config")
[[ ${#matches[@]} == 1 ]] || die 'Expected one exact server_name for downloads.example.invalid'
conf=$(realpath -e "${matches[0]}")
[[ -f $conf ]] || die 'Missing site config'
if grep -q '/newpc' "$work/config"; then die 'Existing /newpc route detected'; fi
if ! command -v curl >/dev/null || [[ ! -x /usr/bin/node ]] || ! command -v openssl >/dev/null || ! command -v python3 >/dev/null; then
  apt-get update
  apt-get install -y --no-remove curl openssl nodejs python3 ca-certificates
fi
/usr/bin/node -e 'if(Number(process.versions.node.split(".")[0])<18)process.exit(1)' || die 'Requires Node.js 18+'
curl -fsS --max-time 15 "$base/" -o "$work/home"
[[ $(curl -sS --max-time 15 -w '%{http_code}' -o /dev/null "$base/newpc/apps.json") == 404 ]] || die 'Route in use'
/usr/bin/node -e 'const s=require("net").createServer();s.listen(18888,"127.0.0.1",()=>s.close())'
cp -p "$conf" "$work/original"
base64 -d > "$work/server.tar.gz" <<'ARCHIVE'
__PAYLOAD__
ARCHIVE
echo "__DIGEST__  $work/server.tar.gz" | sha256sum -c -
mkdir "$work/release"
tar -xzf "$work/server.tar.gz" -C "$work/release" --no-same-owner
sed 's/127.0.0.1:8787/127.0.0.1:18888/' "$work/release/newpc.location.conf" > "$work/location"
sed -e "/^[[:space:]]*server_name[[:space:]]\+downloads[.]example[.]invalid[[:space:]]*;/r $work/location" "$conf" > "$work/new"
grep -q '127.0.0.1:18888' "$work/new" || die 'Cannot locate site config'
changed=0
rollback(){
  set +e
  echo "Deployment failed. Restoring previous site."
  if [[ $changed == 1 ]]; then
    cp -p "$work/original" "$conf"
    "$proxy" -t && systemctl reload "$proxy"
  fi
  systemctl disable --now "$service"
  for path in "$unit" "$app" "$secret"; do
    if [[ -e $path ]]; then mv "$path" "$work/"; fi
  done
  systemctl daemon-reload
}
trap rollback ERR
mv "$work/release" "$app"
find "$app" -type d -exec chmod 755 {} +
find "$app" -type f -exec chmod 644 {} +
printf 'ADMIN_PASSWORD=%s\nPORT=18888\n' "$(openssl rand -hex 24)" > "$secret"
sed 's/newpc/newpc-example/g' "$app/newpc.service" > "$unit"
chmod 644 "$unit"
systemctl daemon-reload
systemctl enable --now "$service"
curl -fsS --retry 5 --retry-connrefused http://127.0.0.1:18888/apps.json -o "$work/catalog"
cmp "$work/original" "$conf"
changed=1
cat "$work/new" > "$conf"
"$proxy" -t
systemctl reload "$proxy"
curl -fsS --retry 3 --retry-all-errors "$base/newpc/apps.json" -o "$work/remote"
cmp "$work/catalog" "$work/remote"
curl -fsS "$base/newpc/NewPC.exe" -o "$work/launcher"
cmp "$app/NewPC.exe" "$work/launcher"
test "$(curl -sS -o /dev/null -w '%{http_code}' "$base/newpc/admin")" = 401
curl -fsS "$base/" -o "$work/after"
cmp "$work/home" "$work/after"
trap - ERR
echo "Verified $base/newpc/ and $base/newpc/admin"
echo "Username admin. Read $secret on a trusted terminal."
