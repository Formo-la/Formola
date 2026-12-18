# Verify the Bible pin

The source for shared guidance is [the Bible at the adopted commit](https://github.com/Formo-la/Bible/blob/2f8ce11cd1853f8b848bcc50eb3c79074b17eb61/BIBLE.md). The [lock](bible.lock) records tag `bible-v4.0.0`, the full commit and the SHA-256 digest of the snapshot. Formola owns the [adoption profile](../docs/genesis/README.md) separately. Its revision is the project commit under review.

Use [the offline entry point](snapshot/BIBLE.md) for routine work. The [snapshot](snapshot/README.md) is a read-only copy of upstream guidance. Its files have the same paths and bytes as the selected source. It is excluded from the product runtime.

## Verify offline

Run this from the Formola repository root with Python 3. It verifies the file set and contents against the approved lock. Inspect changes to the lock and profile against the approved project base separately. A replacement lock cannot authenticate itself.

```sh
python3 - <<'PY'
import hashlib, json
from pathlib import Path

pin = json.loads(Path("governance/bible.lock").read_text(encoding="utf-8"))
if pin["format"] != 2 or pin["snapshot"] != "governance/snapshot":
    raise SystemExit("Unknown lock format or location")
root = Path(pin["snapshot"])
if root.is_symlink() or not root.is_dir() or not Path(pin["profile"]).is_file():
    raise SystemExit("Missing or invalid profile or snapshot")
records = []
for item in root.rglob("*"):
    if item.is_symlink() or not (item.is_file() or item.is_dir()):
        raise SystemExit("Unexpected snapshot entry")
    if item.is_file():
        path = item.relative_to(root).as_posix().encode("utf-8")
        value = hashlib.sha256(item.read_bytes()).hexdigest().encode("ascii")
        records.append(path + b"\0" + value + b"\n")
actual = hashlib.sha256(b"".join(sorted(records))).hexdigest()
if actual != pin["sha256"]:
    raise SystemExit("The snapshot differs from the approved lock")
print(pin["commit"], actual)
PY
```

## Adopt a revision

Follow [PIN-01 and PIN-02](snapshot/chapters/agents.md). Resolve the tag in a trusted source checkout, compare its full commit to the lock and independently compare the selected Git blobs with the snapshot. Record differences in rules and profile assumptions. Update the lock, exact snapshot, onboarding and affected links in one reviewed project change. Retain the previous revision until review completes. An upstream release never switches a task's pin automatically.

## Adoption for Genesis 2

On 18 December 2026 the integration review moved from `bible-v2.0.0` to `bible-v3.0.0`. Lock format 2 and all 13 paths remain stable. The [upstream change](snapshot/CHANGES.md) separates visual defaults from binding outcomes. The [profile](../docs/genesis/README.md) applies UI-05 to UI-07 and records limited exceptions. Recheck UI-02 to UI-04, AI-01 and PRIV-01 with the new fixtures before shipping. No installed workflow or existing executable product needs migration at this documentation base. W0 owns automation. The prior adoption remains reproducible at `genesis-v1.0.0`.

## Adoption for Genesis 3

On 18 December 2026 the project adopted `bible-v4.0.0` from `bible-v3.0.0`. The prior tag, profile and digest remain reproducible at `genesis-v2.0.0`. All 13 paths and format 2 remain unchanged. The [change record](snapshot/CHANGES.md) adds five binding rules and one default. The [foundation trace](../docs/genesis/foundation.md) assigns host fit, safe preferences, one semantic authority, machine access and independent failure tests. The Effect mandate, privacy rules and existing IDs remain in force. W0 checks the new pin and boundaries. No existing application state requires conversion. Revert adoption only as a reviewed unit including instructions, profile, lock and snapshot.
