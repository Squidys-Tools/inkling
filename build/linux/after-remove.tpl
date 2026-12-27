#!/bin/bash

COMPANION='/opt/${sanitizedProductName}/resources/companion/inkling-companion'
LIBRARY='/opt/${sanitizedProductName}/resources/library-service/inkling-library'
APP='/opt/${sanitizedProductName}/${executable}'
AUTOSTART='.config/autostart/inkling-companion.desktop'

# The tray helper, and the library service that keeps running after inkling quits.
background_pids() {
  for process in /proc/[0-9]*; do
    target=$(readlink "$process/exe" 2>/dev/null) || continue
    case "$target" in
      "$COMPANION"|"$COMPANION (deleted)"|"$LIBRARY"|"$LIBRARY (deleted)") printf '%s\n' "${process##*/}" ;;
      "$APP"|"$APP (deleted)")
        if tr '\0' ' ' < "$process/cmdline" 2>/dev/null | grep -Fq '/dist/desktop/service.mjs'; then
          printf '%s\n' "${process##*/}"
        fi
        ;;
    esac
  done
}

# Linux replaces a running executable by unlinking it, so an ordinary upgrade is not removal.
case "${1:-}" in
  remove|purge|disappear)
    pids=$(background_pids)
    if [ -n "$pids" ]; then
      kill $pids 2>/dev/null || true
      attempts=0
      while [ "$attempts" -lt 20 ]; do
        pids=$(background_pids)
        [ -z "$pids" ] && break
        attempts=$((attempts + 1))
        sleep 0.1
      done
      if [ -n "$pids" ]; then
        kill -9 $pids 2>/dev/null || true
      fi
    fi
    ;;
esac

case "${1:-}" in
  remove|purge)
    while IFS=: read -r account password uid gid gecos home shell; do
      [ -n "$home" ] || continue
      entry="$home/$AUTOSTART"
      if [ -L "$entry" ]; then
        rm -f "$entry"
      elif [ -f "$entry" ] && grep -Fq 'X-Inkling-Companion=true' "$entry"; then
        rm -f "$entry"
      fi
    done < /etc/passwd
    ;;
esac

# Delete the link to the binary
# update-alternatives --remove <name> <path>: 'path' must be the registered alternative binary,
# not the generic symlink — see https://man7.org/linux/man-pages/man1/update-alternatives.1.html
if type update-alternatives >/dev/null 2>&1; then
    update-alternatives --remove '${executable}' '/opt/${sanitizedProductName}/${executable}'
else
    rm -f '/usr/bin/${executable}'
fi

APPARMOR_PROFILE_DEST='/etc/apparmor.d/${executable}'

# Remove and unload apparmor profile.
if [ -f "$APPARMOR_PROFILE_DEST" ]; then
  # Unload the profile from the running kernel before deleting the file so the
  # policy is not left enforced until the next reboot.  Mirror the chroot guard
  # used in the after-install script — live AppArmor operations are not
  # meaningful inside a chroot.
  # https://wiki.debian.org/AppArmor/HowToUse
  if apparmor_status --enabled > /dev/null 2>&1; then
    if ! { [ -x '/usr/bin/ischroot' ] && /usr/bin/ischroot; } && hash apparmor_parser 2>/dev/null; then
      apparmor_parser --remove "$APPARMOR_PROFILE_DEST" || true
    fi
  fi
  rm -f "$APPARMOR_PROFILE_DEST"
fi
