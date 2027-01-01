# Test media

A real build starts from Windows install media, so the build path cannot be exercised
without one. This file states which file the tests accept, where it currently lives, and
what the gate verifies before it lets a release through.

## 1. What the fixture is

- An extracted Windows installation medium: a folder that carries `sources\install.wim`, and
  optionally `sources\boot.wim`.
- Step 1 accepts a folder only when it contains `install.wim`; otherwise the card reports
  `No install.wim found in the selected folder.` `boot.wim` is optional extra info (it feeds the
  "image 1 / 2" switcher). The engine steps read their files from `install.wim`, so a folder with
  only `boot.wim` is not a valid install source.
- Retail media carries two images in `boot.wim`: `Microsoft Windows PE` and
  `Microsoft Windows Setup`. A single-image `boot.wim` has already been processed by one of
  the PE builders and cannot stand in for retail media.

## 2. Where the media is

The screenshot that pointed at `E:\iso` describes a machine or a folder that no longer exists:
`E:\iso` is gone and `E:` holds no `.iso` at all. The media on this machine lives under `D:\tmp`:

| Path | Size | Shape |
|-|-|-|
| `D:\tmp\26200.6584_amd64_en-us_professional_8fa6ad88_convert\26100.1.240331-1435.GE_RELEASE_CLIENTPRO_OEMRET_X64FRE_EN-US.ISO` | 4,602,255,360 | retail install media, `sources\boot.wim` plus `install.wim` |
| `D:\tmp\22621.2428_amd64_en-us_professional_ba57f572_convert\22621.1.220506-1250.NI_RELEASE_CLIENTPRO_OEMRET_X64FRE_EN-US.ISO` | 4,470,679,552 | retail install media, not yet inspected |
| `D:\tmp\pe.iso`, `D:\tmp\WinPE\pe.iso`, `D:\tmp\WinPE\pe2.iso`, `D:\tmp\PhoenixPE_en-US_x64.iso` | 401–579 MB | PE images: enough for the copy and mount steps |
| `D:\tmp\WimBuilder2-Full-v2026-03-03\_Factory_\BOOTPE.iso`, `BOOTPE_01.iso` | 566–587 MB | built output of the PE builder |

The extracted `boot.wim` of the first row is the pinned fixture:

| Path | Size | SHA-256 | Role |
|-|-|-|-|
| `A:\tmp\iso-probe\boot.wim` | 505,536,571 | `A01811746B77E5A03FF29833D9123DC886B5EBAC04A2A1710E7AAD3E444E184F` | PE 母体样本，不能单独当安装源；只用于 WIM 头与 XML 解析的样本 |
| `A:\tmp\iso-24h2`（目录） | `install.wim` 3,835,913,093；`sources\boot.wim` 505,536,571 | — | Step 1 truth fixture: extracted 24H2 en-US medium (10.0.26100; `install.wim` 1 image Windows 11 Pro, `boot.wim` 2 images) |

Step 1 reads the selected folder in-process (`banape_core::engine::wim_meta::read`, no `dism`, no
elevation, no ISO mount). On `A:\tmp\iso-24h2` (14:46) the card shows `install.wim（10.0.26100，3.57 GB）`,
`Image 1 / 2`, and the footer `10.0.26100 detected` (screenshot `A:\tmp\shots\iso\real-media-card.png`).
`E:\iso` (the folder in the boss's screenshot) did not exist when A re-checked it at 14:45.

Two facts about it that the UI must not guess:

1. The header declares **2** images (`dwImageCount` at byte 44 reads `02 00 00 00`), which is the
   retail shape: Windows PE plus Windows Setup.
2. The XML probe in `A:\tmp\iso-probe\wiminfo.py` printed only **one** image name, so the probe and
   any `wim_get_info` built the same way cannot be trusted for an image count until the two agree.
   The wizard shows "image N" from that value; a wrong N is a wrong screen.

The PE builder copy `D:\tmp\WimBuilder2-Full-v2026-03-03\_ISO_\sources\boot.wim` (537,647,840 B)
declares one image and is byte-identical to that builder's own output, so it can exercise the WIM
code path but cannot stand in for retail media.

## 3. How to name the fixture

| Variable | Meaning |
|-|-|
| `BANAPE_TEST_ISO` | folder of the extracted medium, or the `boot.wim` itself |
| `BANAPE_TEST_BOOT_WIM_SHA256` | optional pin: the exact `boot.wim` hash the run expects |

An `.iso` path is a skip, not a failure: mounting an image needs elevation, and the gate runs
unelevated. Extract the medium first.

## 4. What the gate verifies

`test media` runs in `pre-release` only, and reads the file without any external tool:

1. the path exists;
2. `sources\boot.wim` is present;
3. the first 208 bytes are a `MSWIM` header, the file declares at least one image, and the
   part number is reported;
4. the SHA-256 matches `BANAPE_TEST_BOOT_WIM_SHA256` when that is set;
5. a single-image `boot.wim` is reported as processed media.

Unset is a skip with the reason; a skip fails a release run.

## 5. Defect this fixture exposed

`WimManager::get_info` in `banape-core` shells out to `wimlib-imagex` and falls back to
`dism /Get-WimInfo`, with a comment that DISM reports work unelevated. On this machine both
assumptions fail:

- `wimlib-imagex` is not installed;
- `dism` answers `Error: 740 Elevated permissions are required to run DISM` from a normal
  process, so the fallback always errors and step 1 WIM detection cannot succeed for a user
  who did not start the app as administrator.

The header above was parsed in 40 lines of ordinary code with no tool and no elevation, which
is the shape the fix should take: read the header and the XML metadata in-process.
