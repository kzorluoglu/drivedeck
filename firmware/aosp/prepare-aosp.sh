#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
    printf 'Usage: bash %s /path/to/android-13.0.0_r83-checkout\n' "$0" >&2
    exit 2
fi

source_dir=$(cd -- "$(dirname -- "$0")" && pwd)
android_tree=$(cd -- "$1" && pwd)
frameworks_base="$android_tree/frameworks/base"
system_ui="$frameworks_base/packages/SystemUI"
product_dir="$android_tree/device/drivedeck/android"
systemui_patch="$source_dir/platform/SystemUI.patch"

if [[ ! -f "$android_tree/build/envsetup.sh" || ! -f "$system_ui/AndroidManifest.xml" ]]; then
    printf 'A complete AOSP source tree is required.\n' >&2
    exit 2
fi

apply_patch=true
if git -C "$frameworks_base" apply --reverse --check "$systemui_patch" 2>/dev/null; then
    apply_patch=false
else
    git -C "$frameworks_base" apply --check "$systemui_patch"
fi

mkdir -p "$product_dir"
cp "$source_dir/Android.bp" "$source_dir/AndroidProducts.mk" "$source_dir/drivedeck_android.mk" \
    "$source_dir/preferred-activities.xml" "$product_dir/"
cp -R "$source_dir/systemui" "$product_dir/"
cp -R "$source_dir/platform/src/." "$system_ui/src/"
cp -R "$source_dir/platform/res/." "$system_ui/res/"

if "$apply_patch"; then
    git -C "$frameworks_base" apply "$systemui_patch"
fi
