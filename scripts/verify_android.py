"""Verify the signed arm64 APK and Gradle's merged manifest using the installed Android tools."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile
import xml.etree.ElementTree as ET
import zipfile


def run(*args):
    result = subprocess.run(args, capture_output=True, text=True, errors="replace")
    if result.returncode:
        raise SystemExit(f"{Path(args[0]).name} failed: {result.stdout[-2000:]} {result.stderr[-2000:]}")
    return result.stdout


def require(condition, message):
    if not condition:
        raise SystemExit(message)


parser = argparse.ArgumentParser()
parser.add_argument("apk", type=Path)
parser.add_argument("--merged", type=Path, required=True)
args = parser.parse_args()
apk = args.apk.resolve()
sdk = Path(os.environ["ANDROID_HOME"])
ndk = Path(os.environ["NDK_HOME"])
bt = sdk / "build-tools" / "37.0.0"
win = os.name == "nt"
exe = ".exe" if win else ""
readelf = next((ndk / "toolchains/llvm/prebuilt").glob("*/bin/llvm-readelf" + exe))
sig = run(bt / ("apksigner.bat" if win else "apksigner"), "verify", "--verbose", "--print-certs", apk)
require("Verified using v2 scheme (APK Signature Scheme v2): true" in sig, "APK v2 signature missing")
badging = run(bt / ("aapt2" + exe), "dump", "badging", apk)
require("package: name='local.fgo.fastclear'" in badging, "Unexpected application ID")
require(re.search(r"^(?:sdkVersion|minSdkVersion):'28'", badging, re.M), "Expected minSdk 28")
require("native-code: 'arm64-v8a'" in badging, "Expected arm64-v8a")
perms = set(re.findall(r"^uses-permission: name='([^']+)'", badging, re.M))
expected = {"android.permission.INTERNET", "android.permission.VIBRATE", "local.fgo.fastclear.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION"}
require(perms == expected, "Unexpected APK permission set: " + str(perms))
android = "{http://schemas.android.com/apk/res/android}"
manifest = ET.parse(args.merged).getroot()
require(manifest.get("package") == "local.fgo.fastclear", "Unexpected merged package")
require(manifest.find("uses-sdk").get(android + "minSdkVersion") == "28", "Unexpected merged minSdk")
require({p.get(android+"name") for p in manifest.findall("uses-permission")} == perms, "Merged permissions differ from APK")
app = manifest.find("application")
require(app.get(android+"allowBackup") == "false" and app.get(android+"usesCleartextTraffic") == "false", "Unexpected backup or cleartext setting")
aligned = run(bt / ("zipalign"+exe), "-c", "-P", "16", "-v", "4", apk)
require("Verification successful" in aligned, "16 KB ZIP alignment failed")
print("APK:", apk, apk.stat().st_size, "bytes", "SHA-256:", hashlib.sha256(apk.read_bytes()).hexdigest())
print("\n".join(line for line in sig.splitlines() if "Verified using v2" in line or "certificate DN:" in line or "certificate SHA-256 digest:" in line))
print("Manifest:", manifest.get("package"), "minSdk=28", "targetSdk=" + manifest.find("uses-sdk").get(android+"targetSdkVersion"), ", ".join(sorted(perms)))
print("zipalign -c -P 16 -v 4: passed")
with zipfile.ZipFile(apk) as archive, tempfile.TemporaryDirectory() as temporary:
    libs = [p for p in archive.infolist() if p.filename.endswith(".so")]
    require(libs and any(p.filename.endswith("/libfgo_fast_clear_lib.so") for p in libs), "Native application library missing")
    for entry in archive.namelist():
        require(not re.search(r"(?i)(?:^|/)(?:local\.properties|\.env|toplogin[^/]*|UserData[^/]*\.json)$|\.(?:keystore|jks|db|sqlite\w*|pem|key)$", entry), "Unexpected private-data file in package")
    project_license = Path(__file__).resolve().parents[1] / "LICENSE"
    require(archive.read("assets/fgo-fast-clear/LICENSE") == project_license.read_bytes(), "Project LICENSE missing or stale")
    print("Project MIT LICENSE matches repository")
    segments = 0
    for lib in libs:
        require(lib.filename.startswith("lib/arm64-v8a/"), "Found another ABI")
        require(lib.compress_type == zipfile.ZIP_STORED, "Native library must be uncompressed")
        # Local header lengths include zipalign's extra padding, unlike the central directory.
        with apk.open("rb") as source:
            source.seek(lib.header_offset)
            header = source.read(30)
        require(header[:4] == b"PK\x03\x04", "Invalid ZIP local header")
        name_size, extra_size = struct.unpack_from("<HH", header, 26)
        data_offset = lib.header_offset + 30 + name_size + extra_size
        require(data_offset % 16384 == 0, f"{lib.filename} not ZIP-aligned at {data_offset}")
        path = Path(temporary) / Path(lib.filename).name
        path.write_bytes(archive.read(lib))
        headers = run(readelf, "-lW", path)
        loads = [l.split() for l in headers.splitlines() if l.split()[:1] == ["LOAD"]]
        require(loads, "Missing ELF LOAD headers")
        for fields in loads:
            offset, vaddr, alignment = (int(fields[i], 16) for i in (1, 2, -1))
            require(alignment >= 16384 and (offset - vaddr) % 16384 == 0, "ELF LOAD 16 KB alignment failed")
        segments += len(loads)
        print(lib.filename, "stored ZIP offset", data_offset, "ELF LOAD alignments:", ", ".join(row[-1] for row in loads))
    print(f"16 KiB aligned: {len(libs)} uncompressed libraries, {segments} ELF LOAD segments")
