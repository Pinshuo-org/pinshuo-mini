#!/usr/bin/env bash
# Signing hook: applies an Authenticode signature to one file. build-installer.sh and NSIS's !finalize both call it.
#   scripts/sign.sh <file>
# The signing command comes from the environment variable PINSHUO_MINI_SIGN_CMD and runs in bash; the path of the file to sign is in $PINSHUO_MINI_SIGN_FILE; the command must sign in place.
# Example (the certificate and password are not stored in the repository; keep them in CI secrets or the local environment):
#   PINSHUO_MINI_SIGN_CMD='osslsigncode sign -pkcs12 "$CERT" -pass "$CERT_PASS" -h sha256 -t http://timestamp.digicert.com -in "$PINSHUO_MINI_SIGN_FILE" -out "$PINSHUO_MINI_SIGN_FILE.signed" && mv "$PINSHUO_MINI_SIGN_FILE.signed" "$PINSHUO_MINI_SIGN_FILE"'
# If PINSHUO_MINI_SIGN_CMD is not set: by default, print a notice and continue (local builds without a certificate); with PINSHUO_MINI_REQUIRE_SIGN=1 it fails instead (for release builds, so an unsigned package is never published).
# This hook has not been run with a real certificate; only the two "command not set" paths have been verified.
set -euo pipefail
file=${1:?usage: sign.sh <file>}
if [ -z "${PINSHUO_MINI_SIGN_CMD:-}" ]; then
  if [ "${PINSHUO_MINI_REQUIRE_SIGN:-0}" = 1 ]; then
    echo "sign: PINSHUO_MINI_SIGN_CMD is not set but PINSHUO_MINI_REQUIRE_SIGN=1: refusing to leave $file unsigned" >&2
    exit 1
  fi
  echo "sign: PINSHUO_MINI_SIGN_CMD not set, $file stays unsigned" >&2
  exit 0
fi
PINSHUO_MINI_SIGN_FILE="$file" bash -c "$PINSHUO_MINI_SIGN_CMD"
echo "sign: signed $file" >&2
