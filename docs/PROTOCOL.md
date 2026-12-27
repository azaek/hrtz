# Zaopin / JinLeMa wireless mouse protocol

How hrtz talks to Zaopin's mice and receivers, worked out for interoperability. Verified against a Z1 PRO MAX (CID 7, MID 4) on the 8K receiver; the other models are recognised by the same handshake but not yet tested.

Commands marked **do not use** can change the device's identity or put it into firmware update or test modes. hrtz never sends them.

## Devices

| | VID | PID | Notes |
|---|---|---|---|
| Mouse (wired) | 0x3554 | 0xF526, 0xF50F, 0xF511 | F511 = a Z11 ("2.4G Dual Mode Mouse") |
| Dongle | 0x3554 | 0xF524, 0xF50D, 0xF527, 0xF5D5 | F527 = 8K dongle (CH32V305); F5D5 = a Z11's 1K receiver ("2.4G Wireless Receiver") |

Models are identified by `CID`/`MID` from the handshake, not by PID. CID 7 = Zaopin. MID: 1 ZI PRO, 2 Z2, 3 Z2 mini, 4 Z1 PRO MAX, 5 Z2 MAX, 6 Z2 mini MAX (the vendor app's list), 8 ZPW MAX (PAW3950, from an owner's report on the 8K receiver, 2026-12-26), 9 Z11 (PAW3311, from an owner's report, 2026-11-12), 11 a Z2 too (PAW3395, from an owner's report on a 4K receiver, 2026-11-17). Device type 5 = 8K dongle.

A Z11's receiver (F5D5) answered the handshake with CID 0 and MID 0 while the Z11 was paired, likely while it slept (it sleeps after 10 s). hrtz takes 0, 0 as a receiver with no mouse paired, and asks again once the receiver says a mouse is there.

Other makers' mice (some from VGN, Lamzu, Pulsar and ATK) share this vendor ID, interface and messages, each with its own CID and memory layout. hrtz asks one the handshake, sees it isn't a Zaopin (or an ATK it runs), and sends it nothing more. Only when its owner starts its check in Inspect a mouse is it read (`src-tauri/src/mice/compx/probe.rs`): the handshake again, `0x03` (is the receiver's mouse linked?), `0x12` (firmware), `0x0E` (profile), `0x17` (long-range mode, on this vendor ID), `0x04` (battery) and `0x08` (its memory, 0x0000 to 0x1AFF, then 0x1B00 to 0x1B2F, where a PAW3955 keeps its stages; a mouse with nothing there doesn't answer), and on ATK's vendor ID `0x10` (who it is), as ATK's app asks. Each question goes into the report as sent, with what came back. A receiver whose mouse isn't linked is asked only the first two, once a second, until the mouse wakes.

Nothing is written to its memory by the reading. `0x02` is sent only to a mouse that's there and gives none of its memory, as its maker's app sends it before reading: `[1]`, the memory asked for again, then `[0]`.

What the memory holds is then read a piece at a time (`pieces.rs`): each setting where a Zaopin or an ATK keeps it, whether its check byte is right, and its value each way hrtz knows to read it (a stage's DPI up to four ways). Memory says where a setting is kept, not what its bytes mean, so the check measures the polling rate from raw input and asks its owner which reading of the DPI stages is theirs.

Its owner can also let hrtz try one change (`probe::Trials`): the row at 0x00 written whole with another polling rate (500 Hz, or 1,000 from 500), read back, the rate counted from raw input, and the two bytes put back as they were. Only where those two bytes read as a rate and the count agreed with it. A change not put back within 45 s, or still set when hrtz quits, is put back by hrtz.

## Transport

Interface `MI_01`, HID collection 5: usage page `0xFF02`, usage `0x02`, 17-byte input and output reports. Plain `WriteFile`/`ReadFile`; each open handle receives its own copy of input reports, so several programs can talk to the mouse at once.

```
offset  0     1    2       3       4       5     6..15    16
        0x08  cmd  status  addrHi  addrLo  len   data[10] checksum
```

- `checksum = (0x55 - sum(bytes[0..15])) & 0xFF`
- `len` is the number of meaningful data bytes, at most 10.
- Requests are sent one at a time. The reply carries the same `cmd`. The vendor's software waits 1 s for a reply (5 s for `0x09`) and tries up to 5 times, with at least 8 ms between writes: the receiver drops packets sent closer together.
- For `0x07` (write flash) the device echoes the full 17-byte packet. Any difference means the write failed.
- `0x0A` arrives unsolicited when something changes on the mouse (see below).

## Commands

| cmd | name | request data | reply data |
|---|---|---|---|
| 0x01 | handshake ("encryption") | len 8, 4 random bytes | `[4]=CID [5]=MID [6]=device type` |
| 0x02 | PC driver status | len 1, `[0]=1 active / 0 inactive` | echo |
| 0x03 | mouse online? | | `[0]!=0` if the mouse is connected to the dongle |
| 0x04 | battery | | `[0]=percent [1]=charging [2..3]=mV (big-endian)` |
| 0x05 | receiver: enter pairing | len 2. The vendor app sends `[0]=0 [1]=0 [2]=CID`: any mouse of that brand. A form with `[0]=CID [1]=MID` also exists (0,0 = any) | |
| 0x06 | pairing status | | `[0]`: 1 pairing, 2 failed, 3 paired. Ask once a second, with other polling paused, and give up after 30 s or if the receiver disappears |
| 0x07 | write flash | addr, len ≤10, bytes | echo |
| 0x08 | read flash | addr, len ≤10 | bytes at addr |
| 0x09 | factory reset | | (slow, 5 s timeout) |
| 0x0A | status changed (device → host) | | bitmask: 0x01 DPI, 0x02 poll rate, 0x04 config, 0x08 DPI LED, 0x10 logo LED, 0x20 LED bar, 0x40 battery |
| 0x0B | set VID/PID | **do not use** | |
| 0x0C | set USB descriptor string | **do not use** | |
| 0x0D | enter USB firmware update | **do not use** | |
| 0x0E | get current profile | | `len 0` = profiles unsupported, else `[0]=index` |
| 0x0F | set current profile | len 1, `[0]=index 0-3` | |
| 0x10 | read CID/MID | | |
| 0x11 | enter MTK (test) mode | **do not use** | |
| 0x12 | firmware version | | `[0..1]` big-endian, e.g. 0x0217 |
| 0x14 | set 4K/8K dongle RGB | len 10, DongleRGB | |
| 0x15 | get dongle RGB | | DongleRGB |
| 0x16 | set long-range mode | len 10, `[0]=0/1` | |
| 0x17 | get long-range mode | | `[0]=0/1` |
| 0xB3 | receiver firmware version | | |

## Flash map (6912 bytes)

Every value is stored with its own check byte so that the group sums to 0x55. A 1-byte value is stored as `v, 0x55-v`; a 3-byte value as `a, b, c, 0x55-a-b-c`. Configuration is changed by writing these encoded bytes back with `0x07`, field by field. The vendor app only writes fields that changed.

| addr | field | encoding / values |
|---|---|---|
| 0x00 | polling rate | pair. `1`=1000, `2`=500, `4`=250, `8`=125, `0x10`=2000, `0x20`=4000, `0x40`=8000 Hz |
| 0x02 | DPI stage count | pair (default 6) |
| 0x04 | current DPI stage | pair, 0-based, must be < count |
| 0x06 | X spindown | pair |
| 0x08 | Y spindown | pair |
| 0x0A | LOD | pair. `3`=0.7 mm, `1`=1 mm, `2`=2 mm |
| 0x0C | DPI stages ×8 | 4 bytes each: `x, y, ex, ck` |
| 0x2C | DPI stage colours ×8 | 4 bytes each: `r, g, b, ck` |
| 0x4C | DPI LED | pairs: mode (0 off, 1 fixed, 2 flicker), brightness, speed, enable |
| 0x60 | buttons ×16 | 4 bytes each: `type, p1, p2, ck` |
| 0xA0 | LED bar | `mode, r, g, b, speed, brightness, ck` + pair at 0xA7 enable |
| 0xA9 | debounce | pair, ms (0-20) |
| 0xAB | motion sync | pair, 0/1 |
| 0xAD | LED-off delay | pair, units of 10 s |
| 0xAF | angle snapping | pair, 0/1 |
| 0xB1 | ripple control | pair, 0/1 |
| 0xB3 | LEDs off while moving | pair, 0/1 |
| 0xB5 | peak performance timeout enable | pair, 0/1 |
| 0xB7 | peak performance timeout | pair, units of 10 s (3=30 s … 90=15 min) |
| 0xB9 | sensor mode | pair. `0`=LP, `1`=HP, `10`=Corded |
| 0xBB | sleep timer | pair, seconds without movement before the mouse sleeps; `0A 4B` = 10 as a Z1 PRO MAX comes. The receiver reports the mouse gone about 6 s later: from the last movement, 10 = 15.9 s, 20 = 25.9 s, 40 = 46.5 s, 80 = 86.2 s, 120 = 126.5 s (5 = 7.6 s). Takes effect at once. The vendor app doesn't offer it |
| 0x100 | shortcuts ×16 | 32 bytes each, see below |
| 0x300 | macros ×16 | 384 bytes each, see below |

### DPI (PAW3395 / PAW3950)

```
raw = dpi / 50 - 1                 # 50-DPI steps
x = y = raw & 0xFF
ex = ((raw >> 8) << 2) | ((raw >> 8) << 6)
decode: dpi = ((x | ((ex >> 6) << 8)) + 1) * 50
```

`ex & 0x22` switches to 100-DPI steps and `ex & 0x11` to doubling; neither is used on the 3395/3950.

### DPI (PAW3311, the Z11)

A table, not steps: the vendor driver's `driver_sensor.h` (`SENSOR_3311_DPI_<dpi>`) gives a code for each DPI from 50 to 10,000 in steps of 50, 200 in all, from 1 to 235 with 35 codes skipped (7, 13, 20, … every 6 or 7). `x = y = code`, `ex = 0`. Zaopin's web app (Control HUB WEB, controlhub.top/zaopin, `sensor.json`) has the same 200 codes and its ranges: 10,100 to 12,000 in steps of 100 as half the DPI with `ex = 0x22` (doubled), then 12,100 to 20,000 with `ex = 0x11` and 20,200 to 24,000 with `0x33`; its `cfg.json` gives the Z11 (MID 9) 12,000 at most, so hrtz offers 50 to 12,000. ATK's table for its PAW3395 SE is the same, code for code (`atk_dpi::Method::Table`).

A DPI-lock button holds one code byte and no `ex`, so on a Z11 it goes to 10,000.

A Z11 as it came (its owner's report): codes 31, 18, 9, 56, 75 and 150 at 0x0C, which are 1,350, 800, 400, 2,400, 3,200 and 6,400 DPI by the table (read 50 per step they'd be 1,600, 950, 500, 2,850, 3,800 and 7,550).

### What each sensor has

From the vendor driver's `driver_sensor.h`: motion sync on the 3395 and 3950 only; the sensor mode, ripple control and angle snapping ("fixline") on the 3395, 3311, 3370, 3335 and 3950; lift-off calibration on the 3395, 3370, 3399, 3335 and 3950. Zaopin's web app (`sensor.json`) agrees, and adds the 3955 and 8980: it shows lift-off only for the 3395, 3370, 3335, 3950, 3955 and 8980, so not on a 3311, and its sensor modes are LP, HP and Corded (Corded automatic). hrtz offers the Z11 no motion sync, no lift-off, and LP and HP, and a Zaopin it doesn't know none of these, nor its DPI.

The web app's `cfg.json` lists Zaopin's models by MID with their sensors: 1 to 3, 7, 10 to 13 a 3395; 4 to 6, 8, 14 to 16 a 3950; 9 a 3311 (the Z11). It names none; hrtz knows 1 to 6, 8 (the ZPW MAX, by its owner), 9 and 11 (a Z2, by its owner).

### Buttons

`type`: 0 disabled, 1 mouse button, 2 DPI, 3 horizontal scroll, 4 fire key, 5 shortcut/media, 6 macro, 7 polling-rate switch, 8 lighting, 9 profile switch, 10 DPI lock, 11 vertical scroll.

- type 1: `p1` = 0x01 left, 0x02 right, 0x04 middle, 0x08 back, 0x10 forward
- type 2: `p1` = 1 loop, 2 up, 3 down
- type 3 / 11: `p1` = 1 left/up, 2 right/down
- type 4: `p1` = interval (10-255 ms), `p2` = repeat count (0 = while held)
- type 6: `p1` = macro slot, `p2` = repeat count / cycle mode
- type 10: `p1` = (DPI / 50) - 1, or the table's code on a PAW3311
- type 5: the action lives in the shortcut slot for this button

Default Z1 PRO MAX layout: 0 left, 1 right, 2 middle, 3 back, 4 forward, 5 DPI loop.

### Shortcut slot (0x100 + i×0x20)

`count` (2-6), then `count` × `[state<<6 | hidType, v0, v1]`, then a check byte over bytes `0..count*3`.
`state`: 0x80 = key down, 0x40 = key up. `hidType`: 0 modifier, 1 key, 2 consumer/media, 3 power, 4 mouse, 5 move XY.

### Macro slot (0x300 + i×0x180)

`nameLen, name[30]`, then at offset 0x1F `count` (2-70), then `count` × `[state<<6 | hidType, v0, v1, delayHi, delayLo]`, then a check byte over `0x1F .. 0x1F + count*5`.

## ATK

ATK's mice use this channel too: the same packets, checksum, commands and flash addresses. hrtz runs every named ATK, VXE and MAD model in ATK HUB 3.2.32's own list (160), in `src-tauri/src/mice/compx/atk_catalog.rs`, and offers on each what its sensor allows (`atk::Sensor`). What differs, from OpenMouse's `mouse-protocol`, ATK's own app and two Inspect a mouse reports from an owner:

- VID 0x373B. The U2 Plus's NearLink receiver is PID 0x10C9 ("NK mouse NANO dongle"); the mouse on its cable is 0x110D. Both have a second `0xFF02:0x02` collection with 19-byte reports (report 0x13); the settings channel is the one with report 0x08.
- The model comes from command `0x10`, reply `[0]=CID [1]=MID` (the U2 Plus is CID 2, MID 78). ATK's app also sends the handshake (`0x01`, as a Zaopin's) and reads only its connection type, `[6]`: 0 a 1K receiver, 1 4K, 4 2K, 5 8K, 8 NearLink; 2 a cable at 1K, 3 at 8K, 6 at 2K, 7 at 4K (0 to 5 as a Zaopin's). It offers 125 to 1,000 Hz on all, up to 8,000 on 3, 5 and 8, 4,000 on 1 and 2,000 on 4. The polling codes at 0x00 are a Zaopin's.
- Some ATK mice (VXE's R1 line, ATK's Dragonfly F1) are on CompX's own vendor ID, 0x3554, as Zaopin's are, several models to a product ID. hrtz sends them the handshake as it would a Zaopin, and takes one whose CID and MID are a model it runs, on a product ID ATK's app lists there, as an ATK.
- Per model, from ATK's app: whether it has a DPI light (its colours and the light at 0x4C aren't offered or written without one), and whether 0 ms debounce is offered.
- DPI stages by sensor (`atk_dpi.rs`; ATK HUB 3.2.32 and mouse-protocol's reading of 3.2.27 agree on these). A 4-byte stage is X, Y, a byte of two mode nibbles (X low, Y high) and a check byte:
  - PAW3395, PAW3395 Ultra, PAW3950, PAW3950 DM: 50 per step, the count's top bits in nibble bits 2-3 (a Zaopin's); above 30,000 (PAW3950), 100 per step with bit 0.
  - PAW3950 Ultra: 10 per step to 10,000, then `(dpi - 10050) / 50` with bit 1; above 30,000 halved with bit 0.
  - PAW3395 SE: a table of 200 codes for 50 to 10,000 (1 to 235, skipping 35); above 10,000 halved with bit 1.
  - PAW3955: 6-byte stages at 0x1B00 + 6i (8 of them): X and Y as `dpi - 1` in 16 bits, flags (bit 0 X doubled, bit 4 Y), check byte; `dpi / 2 - 1` with the flag from 40,000.
  - Not settled, so not offered: PAW3311 and PAW3315 (ATK HUB 3.2.32 uses lookup tables, the SE's and its own; mouse-protocol counts 100 per step from 200) and CORE26K (ATK reads a step-100 and a doubled flag that mouse-protocol doesn't). A Zaopin PAW3311 uses the SE's table (above), which backs ATK HUB's reading, but ATK's table marks 5,050 to 9,000 as doubled where Zaopin's doesn't, so an ATK PAW3311 stays off until an owner's check shows which.
- Lift-off on a PAW3950 Ultra and a PAW3955 is codes 1 to 11 for 0.7 to 1.7 mm, at the same 0x0A: code 2 is 0.8 mm there but 2 mm on a PAW3395. hrtz offers each sensor's own list (an owner's R1 PRO held code 4, 1.0 mm).
- The VXE R1 SE's 1K receiver (0x373B:0x1085) keeps the polling rate in a row of its own (mouse-protocol's "live settings"), not at 0x00: hrtz doesn't offer it there.
- ATK's app writes in groups: the system row 0x00 to 0x09 whole (0x06 and 0x08 hold other settings, written back), the DPI stages and colours two at a time, a PAW3955's stages one at a time. hrtz does the same; mouse-protocol's captures of an R1 Pro Max agree.
- `0x04` battery answers with a length of 2, so only its level and charging are read.
- Writes are echoed, as a Zaopin's are. hrtz also reads each write back, and writes a whole field at a time, as ATK's app does.
- The same as a Zaopin's: the system row (0x00, 0x02, 0x04), lift-off at 0x0A (1 = 1 mm, 2 = 2 mm, 3 = 0.7 mm on a PAW3950), the DPI stages (0x0C, up to six) and colours (0x2C), the DPI light (0x4C; ATK's app offers brightness 16, 128 and 255, speed 1, 3 and 5), debounce (0xA9; 0, 1, 2, 4, 8, 15 or 20 ms), motion sync (0xAB), straight-line correction (0xAF, a Zaopin's angle snapping) and ripple control (0xB1).
- Profiles: ATK's app shows four, read and switched with `0x0E` and `0x0F` as a Zaopin's are. hrtz sends a switch without counting on an answer, asks `0x0E` after, and asks it every second while the mouse is awake, so a switch made on the mouse shows too.
- Different: the sleep time is 0xAD in 10 s steps (a Zaopin's is 0xBB, in seconds; ATK's app reads it at 0xAD, and keeps a sensor sleep at 0xB5/0xB7 too), and Corded sensor mode is 2 at 0xB9 (a Zaopin's is 10).
- Sensor mode: 0xB9 holds 0 (ATK's "basic mode"), 1 (its "competitive" mode, the sensor in high performance) or 2 (its "competitive MAX", the sensor at its limit, which its app warns uses more battery; "corded" in its code), and 3 for the top mode held to 13,000 frames a second on the mice that say they have that choice (bit 0 of the third byte of the version answer, 0x12). ATK's app sets it by writing the six bytes from 0xB5 (the sensor's sleep switch and time as held, then the mode). It offers the first two on every CompX mouse, and the top one on ATK's own (CID 1) and, from a firmware version, on the others its bundled `mouse-upgrade.json` names (`cordedMode`: 1.00, 1.77 or 3.00). hrtz offers the same, by the firmware the mouse says (0x12, read as a Zaopin's: "1.25"); it reads 3 as the top mode and writes 2. An owner's R1 PRO (firmware 1.25) held 2 one morning and 0 later that day.
- Sensor angle: four bytes from 0xBD, set together: the degrees as a signed byte with its check byte, then whether it's applied (1) with its own. ATK's app turns it from -30 to 30 on a dial, and offers it on ATK's own mice and, on the others, from the firmware its `mouse-upgrade.json` gives the model's `sensorAngle` or, without one, its `cordedMode`; never on a model whose features say it has none. hrtz offers the same. An owner's R1 PRO held FF 56 01 54: one degree to the left, applied.
- Buttons: ATK's app lists six on every CompX mouse (left, right, wheel click, the two side buttons, and the one underneath unless the model has none), kept as a Zaopin's are: four bytes each from 0x60 (type, two values, check byte) with the same types (0 off, 1 mouse, 2 DPI, 3 wheel tilt, 4 rapid fire, 5 keys, 6 macro, 7 polling rate, 11 wheel), and a key combination in the button's slot from 0x100 (a count, three bytes an event, a check byte). ATK's app writes one button at a time, and a slot in two packets of ten; it keeps a media key's code only in the slot, where a Zaopin's app keeps it beside the type too. It has types of its own (8, 9, 12) that hrtz keeps as they are, and it sets no hold-for-DPI (10), so hrtz doesn't either. An owner's R1 PRO held the six as they come: left, right, wheel click, back, forward, DPI cycle.
- Sleep: ATK's app offers 30 s, 1, 2, 3, 5, 20, 25 and 30 min. mouse-protocol offers the same on its R1s (R1, R1 PRO MAX, R1 SE+, the X1 Pro Max and A9 Plus NK, and any ATK under 0x3554) and other times elsewhere, so hrtz offers it only there. ATK's app sets it in two places, and so does hrtz: 0xAD in the row from 0xA9, and the sensor's own sleep from 0xB5 (its switch set to 1, its time at 0xB7, the sensor mode at 0xB9 written back as held). An owner's R1 PRO held the same 180 at both. Not on the R1 SE's 0x1085 receiver.
- VXE's R1 receiver 3554:F58A ("VXE NordicMouse 1K Dongle") answers the handshake with a CID that isn't Zaopin's (its mouse's), and takes writes as ATK's 0x373B receivers do: whole groups, echoed (mouse-protocol's captures of an R1 Pro Max on it). hrtz 0.4.1 left it alone as not a Zaopin, and its Inspect report lost the IDs when the connection was dropped; both fixed.
