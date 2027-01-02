#!/bin/sh
# Adapter for the pinned scrcpy 5.2 client. Never forward scrcpy's -s to ADB.
set -eu
case "$POCKETPANE_TRANSPORT" in ''|*[!0-9]*) exit 1 ;; esac
: "${POCKETPANE_ADB:?}" "${POCKETPANE_SERIAL:?}"
case "${1:-}" in
    start-server)
        [ "$#" -eq 1 ] || exit 1
        exec "$POCKETPANE_ADB" start-server
        ;;
    devices)
        [ "$#" -eq 2 ] && [ "$2" = -l ] || exit 1
        listing=$("$POCKETPANE_ADB" devices -l) || exit 1
        # scrcpy still selects by serial internally. Show it only the approved row.
        printf '%s\n' "$listing" | /usr/bin/awk '
            BEGIN { print "List of devices attached" }
            ($1 "") == (ENVIRON["POCKETPANE_SERIAL"] "") && $2 == "device" {
                for (i = 3; i <= NF; i++) {
                    if ($i == "transport_id:" ENVIRON["POCKETPANE_TRANSPORT"]) { print; exit }
                }
            }'
        ;;
    -s)
        [ "$#" -ge 3 ] && [ "$2" = "$POCKETPANE_SERIAL" ] || exit 1
        shift 2
        case "$1" in push|shell|forward|reverse) ;; *) exit 1 ;; esac
        serial=$("$POCKETPANE_ADB" -t "$POCKETPANE_TRANSPORT" get-serialno) || exit 1
        [ "$serial" = "$POCKETPANE_SERIAL" ] || exit 1
        exec "$POCKETPANE_ADB" -t "$POCKETPANE_TRANSPORT" "$@"
        ;;
    *) exit 1 ;;
esac
