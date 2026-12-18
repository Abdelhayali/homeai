#!/bin/bash
# Publish HomeAI X.Y.Z to github.com/Abdelhayali/homeai releases, with the files the in-app updaters read:
#   latest.json          (Windows, tauri-plugin-updater: signed MSI)
#   latest-android.json  (Android: APK url + sha256)
# usage: tools/publish-release.sh 3.68.8 notes.md
set -euo pipefail
V=$1; NOTES=$2; R=Abdelhayali/homeai; cd "$(dirname "$0")/.."
MSI=release/HomeAI_${V}_x64.msi; SIG=desktop/src-tauri/target/release/bundle/msi/HomeAI_${V}_x64_en-US.msi.sig; APK=release/HomeAI_${V}_Android.apk
test -f "$MSI" && test -f "$SIG" && test -f "$APK"
cp "$SIG" "release/HomeAI_${V}_x64.msi.sig"
BASE=https://github.com/$R/releases/download/v$V
python - "$V" "$BASE" "$NOTES" <<'P'
import json,sys,hashlib,os,datetime
v,base,notes=sys.argv[1:4]; n=open(notes,encoding='utf-8').read()
sig=open(f'release/HomeAI_{v}_x64.msi.sig',encoding='utf-8').read().strip()
w={"signature":sig,"url":f"{base}/HomeAI_{v}_x64.msi"}
json.dump({"version":v,"notes":n,"pub_date":datetime.datetime.now(datetime.timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ'),
           "platforms":{"windows-x86_64":w,"windows-x86_64-msi":w}},open('release/latest.json','w',encoding='utf-8'),indent=2)
apk=f'release/HomeAI_{v}_Android.apk'
json.dump({"version":v,"notes":n,"url":f"{base}/HomeAI_{v}_Android.apk","sha256":hashlib.sha256(open(apk,'rb').read()).hexdigest(),"size":os.path.getsize(apk)},
          open('release/latest-android.json','w',encoding='utf-8'),indent=2)
P
gh release create "v$V" -R $R --target main --title "HomeAI $V" --notes-file "$NOTES" "$MSI" "release/HomeAI_${V}_x64.msi.sig" "$APK" release/latest.json release/latest-android.json
