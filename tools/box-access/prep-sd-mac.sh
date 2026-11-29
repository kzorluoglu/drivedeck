#!/bin/bash
# macOS version of prep-sd.sh: formats an SD card as FAT32 (MBR) and writes adbDeviceMode.
# Usage: tools/box-access/prep-sd-mac.sh disk4 [0|1]   (default value 0 = adb/computer mode per Carlinkit)
# Refuses anything that is not an external, removable disk of at most 128 GB.
set -e
DISK="${1:?Disk angeben, z.B. disk4 (siehe: diskutil list external physical)}"
VALUE="${2:-0}"
DISK="${DISK#/dev/}"

INFO=$(diskutil info "$DISK")
echo "$INFO" | grep -qE "Device Location:\s+External" || { echo "$DISK ist nicht extern, Abbruch"; exit 1; }
echo "$INFO" | grep -qE "Removable Media:\s+(Removable|Yes)" || { echo "$DISK ist kein Wechselmedium, Abbruch"; exit 1; }
BYTES=$(echo "$INFO" | sed -nE 's/.*Disk Size:.*\(([0-9]+) Bytes\).*/\1/p')
[ -n "$BYTES" ] && [ "$BYTES" -le 137438953472 ] || { echo "$DISK ist groesser als 128 GB oder Groesse unbekannt, Abbruch"; exit 1; }

echo "$INFO" | grep -E "Media Name|Disk Size"
read -r -p "$DISK wird komplett geloescht. Weiter? (ja) " OK
[ "$OK" = "ja" ] || exit 1

diskutil eraseDisk FAT32 TBOX MBRFormat "/dev/$DISK"
printf '%s' "$VALUE" > /Volumes/TBOX/adbDeviceMode
sync
ls -l /Volumes/TBOX; echo "Inhalt: $(cat /Volumes/TBOX/adbDeviceMode)"
diskutil eject "/dev/$DISK"
echo "FERTIG: Karte in die Box, Box per USB an den Mac, dann: adb devices -l"
