# Android screenshots

Phone captures used for the Google Play listing, taken on the Android build of
Proxmark Studio.

- Device: Redmi `22127RK46C`, Android 16, 1080 × 2160 logical size
- Size: 1080 × 2160 px, opaque PNG — aspect ratio 1:2, the tallest Google Play
  accepts (the long side may not exceed twice the short side)
- Session: live Proxmark5 over Bluetooth LE (real firmware and hardware values)
- Locales: English in this folder, Simplified Chinese in [`zh-Hans`](zh-Hans)

| File | Screen | Shows |
| --- | --- | --- |
| `01-devices.png` | Home | Connected session card: transport, Proxmark5 firmware/bootrom, client version, port and session state |
| `02-terminal.png` | Terminal | `hw version` output from the embedded client, toolbar and status bar |
| `03-files.png` | Files | Workspace browser with the client's session log folder |
| `04-settings.png` | Settings | Theme picker (Graphite/Indigo/Warm/Pine) and language options |

Re-capture the set after interface changes so the listing matches the shipped
build.

## Regenerating

The captures are plain `adb` screenshots, so any Android phone works:

```sh
# 1080 × 2160 at 2:1, ready for Google Play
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
or BLE) so the session is live. Pick the language under **Settings → Language**
(English or Simplified Chinese) and the theme under **Settings → Appearance**.
Hide the keyboard and its IME before capturing the terminal, otherwise the soft
keyboard covers half the screen.
