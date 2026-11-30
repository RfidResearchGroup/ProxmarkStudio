# Phone screenshots (store listing)

Store-ready captures of the Android build of Proxmark Studio, taken on a
1080 × 2160 logical display against a live Proxmark5 connected over Bluetooth LE.

| File | Screen | Shown |
| --- | --- | --- |
| `01-devices.png` | Home | Connected session card: transport, Proxmark5 firmware/bootrom, client version, port and session state |
| `02-terminal.png` | Terminal | `hw version` output from the embedded client, toolbar and status bar |
| `03-files.png` | Files | Workspace browser with the client's session log folder |
| `04-settings.png` | Settings | Theme picker (Graphite/Indigo/Warm/Pine) and language options |

## Specs

- 1080 × 2160 px, 24-bit PNG (RGB, no alpha channel), ~100–250 KB each.
- Aspect ratio 1:2 — the tallest size Google Play accepts (the long side may not
  exceed twice the short side); a raw 1080 × 2400 capture would be rejected.
- Portrait, English UI, dark theme.

## Regenerating

The captures are plain `adb` screenshots, so any Android phone works:

```sh
# 9:18 portrait at 2:1, ready for Google Play
adb shell wm size 1080x2160

# ... open the screen, then:
adb shell screencap -p /sdcard/shot.png
adb pull /sdcard/shot.png
```

Convert the raw capture to an opaque 24-bit PNG before uploading:

```sh
python -c "from PIL import Image; Image.open('shot.png').convert('RGB').save('01-devices.png', optimize=True)"
adb shell wm size reset
```

For the terminal and file screens, connect a Proxmark first (USB, Bluetooth SPP
or BLE) so the session is live. Set the interface language under
**Settings → Language → English** and the theme under **Settings → Appearance**.
