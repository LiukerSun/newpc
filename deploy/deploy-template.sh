#!/bin/bash
set -Eeuo pipefail
umask 077
die(){ echo "$*" >&2; exit 1; }
[[ $EUID == 0 ]] || die 'Run as root'
[[ $# == 1 && -f $1 ]] || die 'Usage: bash deploy.sh site.local.json'
site_config=$(realpath -e "$1")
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
if ! command -v curl >/dev/null || [[ ! -x /usr/bin/node ]] || ! command -v openssl >/dev/null || ! command -v python3 >/dev/null; then
  apt-get update
  apt-get install -y --no-remove curl openssl nodejs python3 ca-certificates
fi
/usr/bin/node -e 'if(Number(process.versions.node.split(".")[0])<18)process.exit(1)' || die 'Requires Node.js 18+'
base64 -d > "$work/server.tar.gz" <<'ARCHIVE'
__PAYLOAD__
ARCHIVE
echo "__DIGEST__  $work/server.tar.gz" | sha256sum -c -
mkdir "$work/release"
tar -xzf "$work/server.tar.gz" -C "$work/release" --no-same-owner
/usr/bin/node "$work/release/render.mjs" "$site_config" "$work/rendered"
mapfile -t fields < "$work/rendered/settings"
[[ ${#fields[@]} == 9 ]] || die 'Invalid rendered configuration'
host=${fields[0]}
base=https://$host
path_prefix=${fields[1]}
service=${fields[2]}.service
unit=/etc/systemd/system/$service
app=${fields[3]}
secret=${fields[4]}
state=/var/lib/${fields[5]}
upstream=${fields[6]}
for path in "$app" "$unit" "$secret" "$state"; do
  [[ ! -e $path && ! -L $path ]] || die "Already exists, refusing to overwrite $path"
done
[[ -d $(dirname "$app") && -d $(dirname "$secret") ]] || die 'Create the application and environment file parent directories first'
"$proxy" -T > "$work/config" 2>"$work/test.log" || die 'Existing proxy config failed validation'
mapfile -t matches < <(awk -v wanted="$host" '
/^# configuration file / { file=$4; sub(/:$/,"",file); next }
$1=="server_name" && $2==wanted";" && NF==2 {print file}
' "$work/config")
[[ ${#matches[@]} == 1 ]] || die 'Expected one exact server_name'
conf=$(realpath -e "${matches[0]}")
[[ -f $conf ]] || die 'Missing site config'
if grep -Fq "$path_prefix" "$work/config" || grep -Fq '/NewPCSetup.exe' "$work/config"; then die 'Existing route detected'; fi
curl -fsS --max-time 15 "$base/" -o "$work/home"
[[ $(curl -sS --max-time 15 -w '%{http_code}' -o /dev/null "$base$path_prefix/apps.json") == 404 ]] || die 'Route in use'
/usr/bin/node -e 'const s=require("net").createServer();s.listen(Number(process.argv[2]),process.argv[1],()=>s.close())' "${fields[7]}" "${fields[8]}"
cp -p "$conf" "$work/original"
awk -v wanted="$host" -v location="$work/rendered/location.conf" '
{ print }
$1=="server_name" && $2==wanted";" && NF==2 {
  while ((getline line < location) > 0) print line
  close(location)
  found++
}
END {if (found!=1) exit 1}
' "$conf" > "$work/new"
grep -Fq "$upstream" "$work/new" || die 'Cannot locate site config'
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
password=$(openssl rand -hex 24)
printf 'ADMIN_PASSWORD=%s\n' "$password" > "$secret"
unset password
install -m 644 "$work/rendered/$service" "$unit"
systemctl daemon-reload
systemctl enable --now "$service"
curl -fsS --retry 5 --retry-connrefused "http://$upstream/apps.json" -o "$work/catalog"
cmp "$work/original" "$conf"
changed=1
cat "$work/new" > "$conf"
"$proxy" -t
systemctl reload "$proxy"
curl -fsS --retry 3 --retry-all-errors "$base$path_prefix/apps.json" -o "$work/remote"
cmp "$work/catalog" "$work/remote"
curl -fsS "$base$path_prefix/NewPC.exe" -o "$work/launcher"
cmp "$app/NewPC.exe" "$work/launcher"
test "$(curl -sS -o /dev/null -w '%{http_code}' "$base$path_prefix/admin")" = 401
curl -fsS "$base/" -o "$work/after"
cmp "$work/home" "$work/after"
trap - ERR
echo "Verified $base$path_prefix/ and $base$path_prefix/admin"
echo "Read $secret on a trusted terminal."
