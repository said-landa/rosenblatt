#!/bin/bash
set -euo pipefail

ios_directory="$(cd "$(dirname "$0")" && pwd)"
mode="${1:-simulator}"
if [[ $# -gt 0 ]]; then shift; fi
build_arguments=(
    -project "$ios_directory/Rosenblatt.xcodeproj"
    -scheme Rosenblatt
    -derivedDataPath "$ios_directory/build/DerivedData"
)

case "$mode" in
    simulator)
        xcodebuild "${build_arguments[@]}" -configuration Debug \
            -destination 'generic/platform=iOS Simulator' \
            CODE_SIGNING_ALLOWED=NO "ARCHS=$(uname -m)" "$@" build
        ;;
    device)
        xcodebuild "${build_arguments[@]}" -configuration Release \
            -destination 'generic/platform=iOS' \
            CODE_SIGNING_ALLOWED=NO "$@" build
        ;;
    archive)
        xcodebuild "${build_arguments[@]}" -configuration Release \
            -destination 'generic/platform=iOS' \
            -archivePath "$ios_directory/build/Rosenblatt.xcarchive" \
            "$@" archive
        ;;
    *)
        echo "Usage: $0 simulator|device|archive [Xcode build settings]" >&2
        exit 1
        ;;
esac
