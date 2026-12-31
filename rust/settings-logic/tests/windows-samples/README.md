# Samples of one change to `40-sway-tweaks.conf`

The Settings center and Sway Tweaks both write this file. Each folder is one change, and both apps must give the same result, byte for byte:

- `before.conf`: the file before; without it, the file doesn't exist yet.
- `change`: `setting = value`, or `setting =` to remove the setting. `""` is an empty value, not a removal.
- `after.conf`: the file after; without it, the change is refused and nothing is written.

The two repositories keep the same copy of this folder.
