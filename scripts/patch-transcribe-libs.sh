#!/usr/bin/env bash
# patch-transcribe-libs.sh — fix the CBLAS link defect in the prebuilt
# transcribe libraries (src-tauri/transcribe-libs/).
#
# The prebuilt libtranscribe.so.0.2 calls the CBLAS C interface
# (cblas_sgemm on the parakeet/nemotron CPU path) but its DT_NEEDED only
# declares libblas.so.3. On systems where libblas.so.3 is Netlib reference
# BLAS — the C interface lives in a separate libcblas.so.3, as on DarkArch —
# the first cblas call aborts the process:
#
#   symbol lookup error: .../libtranscribe.so.0.2: undefined symbol: cblas_sgemm
#
# The whisper CPU path never calls cblas, so only the streaming parakeet
# model (nemotron) triggers the crash; whisper sessions look unaffected.
#
# The script adds libcblas.so.3 to libtranscribe's NEEDED list and bundles
# the system libcblas next to the library; the library's RUNPATH is $ORIGIN,
# so the bundled copy is loaded first. Idempotent — re-run on every fresh
# library drop or deploy.
#
# Requires: patchelf (Arch: `sudo pacman -S patchelf`) and a system
# libcblas.so.3 (Arch: `sudo pacman -S blas`).
set -euo pipefail

cd "$(dirname "$0")/../src-tauri/transcribe-libs"

command -v patchelf >/dev/null || {
  echo "patchelf is required (Arch: sudo pacman -S patchelf)" >&2
  exit 1
}
cache="$(ldconfig -p)"
cblas="$(awk '$1 == "libcblas.so.3" { print $NF; exit }' <<< "$cache")"
[ -n "${cblas:-}" ] || {
  echo "libcblas.so.3 not found in the ldconfig cache (Arch: sudo pacman -S blas)" >&2
  exit 1
}

lib=libtranscribe.so.0.2
[ -f "$lib" ] || { echo "$lib not found in $(pwd)" >&2; exit 1; }

needed="$(readelf -d "$lib" | sed -n 's/.*Shared library: \[\(.*\)\].*/\1/p')"
if grep -qx libcblas.so.3 <<< "$needed"; then
  echo "$lib: libcblas.so.3 already NEEDED"
else
  patchelf --add-needed libcblas.so.3 "$lib"
  echo "$lib: added NEEDED libcblas.so.3"
fi

# Bundle the system libcblas next to the library; cp -n keeps an existing
# copy stable across re-runs.
cp -n "$cblas" libcblas.so.3
echo "libcblas.so.3: bundled $cblas"

lddout="$(ldd "$lib")"
if grep -qF 'libcblas.so.3' <<< "$lddout"; then
  echo "OK: $lib links libcblas.so.3"
else
  echo "verification failed: libcblas.so.3 missing from ldd($lib)" >&2
  exit 1
fi
