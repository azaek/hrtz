// Facts from OpenMouse's mouse-protocol (https://github.com/OpenMouse-Project/mouse-protocol),
// commit d2b86affbfef125f9a3cac310931b872416c9d16:
// src/bitmouse/index.ts (BITMOUSE_MICE_BY_CID_MID, BITMOUSE_PRODUCTS), which has them from ATK's
// own app (ATK HUB, v3-hub.atk.store). Translated to Rust for hrtz, 2026-12-16. Copyright (C) the
// OpenMouse contributors. AGPL-3.0-or-later.

//! ATK's mice on its BITMOUSE protocol: each model by the maker and model IDs it answers with
//! (CID, MID), its name in ATK's app, and its sensor; the USB product IDs ATK's app lists for them
//! on a cable, and their receivers'. Generated; regenerate rather than edit (hrtz-notes ATK.md
//! says how).

/// One model, as ATK's app lists it. `name` is "Mouse" where ATK's app hasn't named it yet.
pub struct Mouse {
    pub cid: u8,
    pub mid: u32,
    pub name: &'static str,
    pub sensor: &'static str,
}

pub const MICE: [Mouse; 83] = [
    Mouse { cid: 1, mid: 1, name: "ATK ZERO", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 2, name: "ATK A9 Ultimate 3.0", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 3, name: "ATK Ghost Ultimate", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 4, name: "ATK A9 Mini +", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 6, name: "ATK A9 Air +", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 7, name: "ATK A9 ULTRA MAX 2.0 +", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 8, name: "ATK ZERO +", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 9, name: "ATK A9 Ultimate +", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 10, name: "ATK PHANTOM ULTIMATE", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 11, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 12, name: "ATK X1 ULTIMATE 2.0+", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 13, name: "ATK X1 Ultra Max 2.0 + Tri-Mode", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 14, name: "ATK X1 Air+", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 15, name: "ATK A9 Ultimate +", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 16, name: "ATK A9 Mini", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 17, name: "ATK F1 V3 ULTIMATE+", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 18, name: "ATK F1 V3 ULTIMATE+", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 19, name: "ATK F1 V3 ULTRA MAX", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 20, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 21, name: "ATK PHANTOM ULTIMATE", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 22, name: "ATK A9 Ultimate", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 23, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 24, name: "ATK ZERO + GENGAR EDITION", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 25, name: "Mouse", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 26, name: "ATK A9 Air", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 27, name: "ATK F1 V3 ULTIMATE", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 28, name: "ATK F1 V3 ULTIMATE+", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 29, name: "Mouse", sensor: "PAW3950Ultra" },
    Mouse { cid: 1, mid: 30, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 31, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 33, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 34, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 35, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 36, name: "ATK PHANTOM ULTIMATE", sensor: "PAW3955Master" },
    Mouse { cid: 1, mid: 38, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 2, mid: 1, name: "ATK A9 Pro Max 2.0 NK", sensor: "PAW3395Ultra" },
    Mouse { cid: 2, mid: 2, name: "ATK A9 SE NK", sensor: "PAW3311" },
    Mouse { cid: 2, mid: 3, name: "ATK A9 2.0 NK", sensor: "PAW3395SE" },
    Mouse { cid: 2, mid: 4, name: "ATK A9 Plus NK", sensor: "PAW3395Ultra" },
    Mouse { cid: 2, mid: 5, name: "VXE V3 NK", sensor: "PAW3311" },
    Mouse { cid: 2, mid: 6, name: "VXE V3 PRO NK", sensor: "PAW3395SE" },
    Mouse { cid: 2, mid: 7, name: "VXE V3 Plus", sensor: "PAW3395Ultra" },
    Mouse { cid: 2, mid: 8, name: "VXE R1 NK", sensor: "PAW3395SE" },
    Mouse { cid: 2, mid: 9, name: "VXE R1 S NK", sensor: "PAW3311" },
    Mouse { cid: 2, mid: 13, name: "ATK A9 Plus 2.0+", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 14, name: "ATK A9 Pro Max 2.0 NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 15, name: "VXE V3 PRO Max", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 16, name: "ATK X1 SE Nearlink", sensor: "PAW3395SE" },
    Mouse { cid: 2, mid: 17, name: "VXE R1 PRO MAX 2.0 NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 18, name: "Mouse", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 19, name: "VXE R2 SE NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 20, name: "ATK A9 NB ULTRA", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 21, name: "VXE V3 NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 22, name: "VXE R1 SE+", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 23, name: "Mouse", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 25, name: "ATK U2 Plus NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 26, name: "ATK A9 Plus NK", sensor: "PAW3950DM" },
    Mouse { cid: 2, mid: 27, name: "ATK A9 Pro Max 2.0 NK", sensor: "PAW3950DM" },
    Mouse { cid: 2, mid: 28, name: "VXE R1 NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 29, name: "ATK A9 3.0 NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 30, name: "VXE V3 PRO NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 31, name: "VXE R1 S NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 32, name: "ATK A9 SE 3.0 NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 33, name: "ATK X1 SE NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 34, name: "ATK A9 Plus 3.0 NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 35, name: "ATK A9 Pro Max 3.0 NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 36, name: "Mouse", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 37, name: "Mouse", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 38, name: "ATK A9 3.0 NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 39, name: "ATK A9 SE 3.0 NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 40, name: "ATK A9 Plus 3.0 NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 41, name: "ATK A9 Pro Max 3.0 NK", sensor: "PAW3950Ultra" },
    Mouse { cid: 2, mid: 42, name: "VXE R1 SE+", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 43, name: "VXE R1 NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 44, name: "VXE R1 S NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 45, name: "VXE V3 NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 46, name: "Mouse", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 47, name: "Mouse", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 48, name: "VXE V3 Silent NK", sensor: "PAW3315" },
    Mouse { cid: 2, mid: 49, name: "VXE V3 Pro Silent NK", sensor: "CORE26K" },
    Mouse { cid: 2, mid: 50, name: "ATK X1 V3 SE NK", sensor: "CORE26K" },
    Mouse { cid: 5, mid: 3, name: "Mouse", sensor: "PAW3955Master" },
    Mouse { cid: 8, mid: 1, name: "ATK ZERO +", sensor: "PAW3955Master" },
];

/// The receivers' USB product IDs (ATK's vendor ID, 0x373B).
pub const RECEIVERS: [u16; 20] = [
    0x1155, 0x11DC, 0x1216, 0x124F, 0x1290, 0x1291, 0x12AF, 0x12CD, 0x12D1, 0x12EA, 0x1302, 0x1315, 0x1332, 0x133E,
    0x133F, 0x1346, 0x1347, 0x1348, 0x134B, 0x1375,
];

/// The product IDs ATK's app lists for these mice on a cable.
pub const WIRED: [u16; 82] = [
    0x1154, 0x11DB, 0x1211, 0x1213, 0x1214, 0x1215, 0x1222, 0x1223, 0x1224, 0x123A, 0x124C, 0x124D, 0x1251, 0x1263,
    0x1264, 0x1268, 0x127B, 0x1287, 0x1288, 0x128F, 0x1299, 0x129A, 0x129E, 0x12A3, 0x12B1, 0x12CE, 0x12D0, 0x12D2,
    0x12D8, 0x12D9, 0x12DC, 0x12DE, 0x12E1, 0x12E3, 0x12EC, 0x12F1, 0x1300, 0x1301, 0x1304, 0x1305, 0x1306, 0x1307,
    0x1308, 0x130B, 0x130E, 0x130F, 0x1310, 0x1311, 0x1312, 0x1314, 0x1324, 0x1325, 0x1326, 0x1331, 0x1337, 0x1338,
    0x133C, 0x133D, 0x1343, 0x1344, 0x1345, 0x134C, 0x134D, 0x134E, 0x134F, 0x1350, 0x1357, 0x135A, 0x135B, 0x135C,
    0x135D, 0x135E, 0x1366, 0x1367, 0x1368, 0x1369, 0x1371, 0x1372, 0x1374, 0x1376, 0x137E, 0x1385,
];
