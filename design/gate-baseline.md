# 门禁与测试基线 v1（GPUI，评审侧）

> 这份是设计侧的测量基线。产品门禁条目在 `docs/gate-baseline.md`，同名不同用途。

> **铁律：基线条目只写从图上量出来的数，不拿 CSS / 样式意图推算。** 像素门禁照实测值比，样式值只留在样式描述里。同一个毛病已经出现过三次：日志体写 `158`（实测 156）、A08 分段写 `88 / 80 / 105`、日志卡盒写 `475–633`（实测 463–618），都是把样式表加出来的数当测量值，照它们比会一直红。

## 1. 入口与退出码

- 单入口沿用 `python scripts/gate.py --level pre-commit|pre-push|pre-release`；退出码 0 通过 / 1 失败 / 2 有 SKIP。
- 测试结果用 `cargo test` 原生输出，不生成自写 HTML 报告；需要机器可读时加 `cargo nextest run --message-format libtest-json`，产物放 `A:\tmp\`。
- 构建临时目录 `CARGO_TARGET_DIR=A:\tmp\banape-gpui-target`，`A:\code\BanaPE-gpui\target` 不入库。
- 工具链：工程根目录必须有 `rust-toolchain.toml`，channel 固定为 `nightly-2026-11-03`（或经评审升级并记录在此文档）。`gpui = "=0.3.0"` 的 `gpui-macros` 使用 unstable 的 `trim_prefix_suffix`，在 stable 1.99.0 上直接报 E0658；不固定工具链的机器会在第一步编译失败。

## 2. 分档检查项

### 2.1 pre-commit（秒级）

- `rust-toolchain.toml` 存在且 channel 为固定 nightly；所有 `cargo` 命令经 rustup override 走该工具链
- `cargo fmt --all -- --check`
- `cargo check --locked`（`Cargo.lock` 入库）
- 依赖守卫：`cargo tree --locked -e all` 不含 `tauri` / `webkit` / `webview` / `wry`
- 令牌守卫：`Rgba` / `hsla` / `rgb(` / `#` 字面色值只出现在主题模块（`src/theme.rs` 或同名模块）
- i18n 守卫：5 语言键集合相等、占位符一致、无空值
- 文档守卫：根目录 Markdown 白名单（`README.md`、`README.zh-CN.md`、`AGENTS.md`、`AGENTS.local.md`、`CHANGELOG.md`）

### 2.2 pre-push（分钟级）

- `cargo build --locked`
- `cargo clippy --all-targets --locked -- -D warnings`
- `cargo test --all-targets --locked`
- 字体守卫：`include_bytes!` 引用的字体文件存在，扩展名 `.ttf` / `.otf`（`add_fonts` 不接受 woff2）；字体 name 表须能被 GPUI 按族名解析
- 字形守卫：引擎事件文本（`BuildLog` / `TestLog` 等非 i18n 文案）中的每个非 ASCII 字符都在随包字体 cmap 内；禁止 emoji（随包四个子集缺 `✅` `❌` `✗` `−` `⌄`）
- `gpui` 版本精确锁定：`gpui = "=0.3.0"`，`Cargo.lock` 入库

### 2.2.1 界面语言解析（默认跟随系统）

- 解析规则：显式选择 > 系统首选 UI 语言列表中第一个受支持语言 > `en`
- 系统读取用 `sys_locale::get_locales()`（顺序列表），**不得**只用 `get_locale()` 的首条，否则首选语言不受支持时会跳过用户可读的第二选择直接退英文
- 只按主语言子标签匹配：`zh-Hans-CN` / `zh-CN` / `zh_CN` / `zh-TW` / `zh-HK` → `zh-CN`；`ja-JP` / `ko-KR` / `ru-RU` / `en-GB` 同理
- 五语之外的系统语言（`de-DE`、`fr-FR`…）落到 `en`，不得落到列表首项
- 用户选择持久化到 `%APPDATA%\BanaPE\prefs.json` 的 `language: null | "zh-CN" | "en" | "ja" | "ko" | "ru"`；`null` 表示跟随系统。不得写 `current_dir`（`ConfigManager` 现在就在 `current_dir` 写 `config.json`，从快捷方式或 Program Files 启动时会漂移或写失败）
- 只保留一个语言枚举（`i18n::Lang`）；`main.rs` 里的 `Locale` 与之重复，合并后再测
- 断言：`pick(["de-DE","ja-JP"]) == "ja"`、`pick(["de-DE","fr-FR"]) == "en"`、`pick(empty) == "en"`、五个受支持标签往返不变、`prefs.json` 缺字段时回到 `null`
- 人工验收：Windows「设置 → 时间和语言 → 语言」把首选语言换成任意支持的语种后重启应用，界面与字体族同步切换

### 2.3 pre-release（小时级）

- `cargo build --release --locked` 与 `cargo test --release --locked`
- 像素基线对比：1120×740 与 800×600 两档、v14 的 15 个状态，基线取自 `A:\code\BanaPE-design\assets\v14\`
- 人工验收清单（全部 SKIP 记原因，SKIP 不算通过）：真窗口拖动、最小化 / 最大化 / 关闭、贴边、125% 与 150% 缩放、中文 IME、读屏（讲述人）、未装 Noto 的干净 Windows

## 3. 测试分层

1. 单元 `#[test]`：纯数据与纯函数 —— 预设匹配、分支三态、子组归属、估算值、i18n 格式化。
2. 引擎状态 `#[test]`（`banape-core`）：`build_is_running` 状态转换、重复 `build_start` 拒绝、事件顺序 `BuildStep → BuildLog → … → BuildComplete`、失败 / 取消只出 `BuildError`。
3. 实体 / 状态 `#[gpui::test]` + `TestAppContext`：四步向导状态机（每步 `canAdvance` 与禁用态提示）、组件树开关与三态、语言切换后全部导出文案同步（含构建 11 步三态文案）。
4. 像素基线：离屏渲染器（GPUI Kit 文档的 offscreen renderer）出图对比；`gpui-shot 0.1` 钉在旧版 GPUI `v0.224.8`，不采用。
5. 人工验收：见 2.3。

## 4. 首轮评审项（按已落地代码更新）

- `gpui = "=0.3.0"` 精确锁版，`Cargo.lock` 入库；`rust-toolchain.toml` 固定 nightly
- 字体字节经 `text_system().add_fonts` 注册，不读系统字体目录；KR 族名按 nameID 16（`Noto Serif KR` / `Noto Sans KR`），nameID 1 带 `Thin` / `ExtraLight` 后缀
- 依赖树无 tauri / webkit / webview2
- 颜色、字号、间距、圆角只在主题模块定义；视图层不出现字面量
- 引擎日志不向 UI 预置英文文案与 emoji：`BuildLog.text` 改为按结构化字段由 UI 生成，或由 UI 按 `level` 着色并忽略文本语言
- `build_start` 与 `api::AppState` 共用同一个 WIM 管理器实例，或明确二者互不相干并在文档写清
- 构建任务异常退出（panic）时清理 build slot，不留下「永远 Build already in progress」
- `BuildStatus.status` / `level` 用枚举，不用裸字符串
- 原 Vue 版遗留问题不作为豁免：步骤副文案三态、占位符对比度（原 `#9a9488` 对白底 3.01:1 不达 AA）、状态变化需有可访问播报

## 5. 守卫实跑（2027-01-01 12:4x，对象 `A:\code\BanaPE-gpui`）

`py -3 scripts/gate.py --level pre-commit`：**11 通过 / 0 失败 / 0 跳过，退出码 0**。
`cargo test --workspace --offline`：**12 通过 / 0 失败**（bin 单元 10、`engine_contract` 1、`engine_events` 1）。

| 守卫 | 结果 | 实测说明 |
|-|-|-|
| toolchain pinned | 通过 | `nightly-2026-11-03-x86_64-pc-windows-msvc`，由仓库根 `rust-toolchain.toml` 覆盖 |
| cargo fmt --check | 通过 | |
| cargo check --locked | 通过 | 加 `app/` 成员后 `Cargo.lock` 重新生成过一次 |
| dependency guard | 通过 | `cargo tree` 中 tauri / webkit / webview / wry 命中 0 |
| token guard | 通过 | 扫 9 个 Rust 文件、1 个源码根（`app/src`），主题模块除外 |
| i18n guard | 通过 | `app/assets/i18n` 五语言各 398 键、占位符一致，1 份副本逐字节相同 |
| asset root | 通过 | `app/assets` 一棵树 24 文件（字体 16、i18n 5、json 3），无第二棵树 |
| drop surface guard | 通过 | `SURFACE_DROP = #FCFBF8` 定义在 `app/src/theme.rs`，唯一引用 `app/src/view.rs:1151` |
| docs guard | 通过 | 根 Markdown 只允许 `AGENTS.md`、`README.md`，全树 22 个文件 |
| build output ignored | 通过 | `.gitignore` 覆盖 `target`、`bin/x64`、`config.json`、`AGENTS.local.md`；盘上未忽略产物 0 个 |
| lockfile present and not ignored | 通过 | `Cargo.lock` 存在、未被忽略且已跟踪 |

**同一天 10 分钟后，同一棵树不能编译。** 12:5x `cargo test` 报 `app/src/view.rs` 4 个编译错误（E0061 / E0277 / E0425），同时 `app/src/data/icons.rs` 是未跟踪的新文件、`app/src/data/mod.rs` 正在改。上面这份绿是某一时刻的快照，不是树的当前状态；读数前先跑一遍，别引用别人的。

`cargo` 必须用 PATH 上的 `cargo`（rustup 代理），不要直接调 toolchain 目录里的 `cargo.exe`：那样 cargo 按 nightly 传 `-Z embed-metadata=no`，而 `rustc` 解析到默认稳定链，报「the option `Z` is only accepted on the nightly compiler」，看起来像代码坏了。

pre-push 档含 `font guard`、`glyph guard`、`clippy -D warnings`、`cargo test --workspace --all-targets`；已知 `clippy` 178 条 warning，`-D warnings` 会红，该档与 pre-release 未跑。

## 6. 旧栈清理：已执行，旧仓库已不在

`A:\code\BanaPE` 整个目录已删除（不是「只剩文档」），`A:\code` 下只有 `BanaPE-core`、`BanaPE-design`、`BanaPE-gpui`。执行时多个成员在同一棵树上并行，`assets/` 被删过两次、复原过两次。

| 项 | 现状 |
|-|-|
| `src/`、`src-tauri/`、`dist/`、`node_modules/`、`index.html`、`vite.config.js`、`package*.json`、根 `patches/`、`scripts/`、`docs/` | 已删 |
| 旧仓库本体 | 目录已删；完整历史在 `A:\tmp\banape-legacy-20270101\BanaPE-history.bundle`（725 KB，`git bundle verify` 报 records a complete history），旧树快照与 `git-diff-HEAD.patch` 同目录 |
| `src-gpui/`（第二份 GPUI 实现） | 已删，5880 文件 / 1.64 GB。删前逐文件比对：35 个非 target 文件里 32 个在 `app` 有更新版本，3 个按规矩不带 |
| `src/components/AppIcon.vue` | 不在旧仓库 HEAD，但未丢失：快照 `A:\tmp\banape-legacy-20270101\src\components\AppIcon.vue`，或旧历史里的 checkpoint `94f2ac7` |
| `src-tauri/icons/icon.ico`、`icon.svg` | 保留在快照 `A:\tmp\banape-legacy-20270101\src-tauri\icons\`，尚未收进仓库 |
| 根包 `src/`（11 文件，`shell.rs`/`step1.rs`/`lib.rs`/`main.rs` 与一套重复的 i18n、icons、components、theme） | 已删，**不可恢复**：`BanaPE-gpui` 建仓前删的，`git log --all -- src/lib.rs` 为空，`A:\tmp` 下也搜不到副本 |
| `app\tools\export_from_vue.mjs` | 已删，**不可恢复**（未进过 git）。输入 `App.vue` 本就不存在，`app\src\data\catalog.rs` 是唯一维护源 |
| 恢复旧栈 | 用 bundle：`git clone A:\tmp\banape-legacy-20270101\BanaPE-history.bundle` |

随根包一起消失的还有它那 44 条测试（全量测试从 56 条降到 12 条）。那 44 条覆盖的是 loader 的重复件（i18n、icons、components 解析），同构用例在 `app/src` 里有对应，但原件未进过 git、无副本，**无法核对是否含独有断言**，只能记为不可核对的丢失。

## 7. git 缺席不再算 SKIP

`build output ignored` 与 `lockfile committed` 两条曾因「目录不是 git 仓库」长期跳过。跳过不算通过，也不该长期挂着：git 缺席是可静态判定的状态，不是「外部环境不在场」。规则与落地情况：

1. `build output ignored`：不读 git。解析 `.gitignore`，要求覆盖 `target`、`bin/x64`、`config.json`、`AGENTS.local.md`；再扫树内是否存在未被忽略的 `target`、`*.exe`、`bin/x64`。纯文件判定，任何环境都应给 PASS 或 FAIL。**已落地**，见 §5。
2. `lockfile committed` 改名 `lockfile present and not ignored`：`Cargo.lock` 在仓库根存在、且不被 `.gitignore` 覆盖；处于工作树时才追加 `git ls-files --error-unmatch`。报告里必须用弱形态的名字，不许沿用 `committed`。**已落地**，当前输出 `present, not ignored and tracked`。
3. SKIP 只保留「外部设备或介质不在场」一类（例如没有零售 Windows 介质），必须写原因，`--fail-on-skip` 下红。git 状态不属此列。
4. 仓库已存在，此条按事实记录：`.git` 出现在 12:2x（不是评审批准后建的），当前 4 个提交、57 个跟踪文件、无远端。第 3、4 个提交（`77cb81c`、`8e74e87`）修的是同一件事（`.claude/skills` junction 被跟踪），属于两个执行者同时收尾留下的重复记录。提交未经老板「提交」二字，按项目规则属流程违规，是否回退或压缩由老板定。

## 8. 当前未决（事实，非判断）

- 树正在被并行修改：`git status` 9 条（7 改 + 2 未跟踪），其中 `app/src/view.rs`、`app/src/app.rs`、`app/src/data/mod.rs`、`app/src/data/icons.rs`、`scripts/gate.py` 都在别人手上，此刻不能编译（§5 末）。
- `clippy --workspace --all-targets` 178 条 warning，pre-push 的 `-D warnings` 必红；pre-push 与 pre-release 两档从未跑过。
- `icon.ico` / `icon.svg` 只在 `A:\tmp` 快照与旧 bundle 里，发行包需要它们，搬进仓库要老板同意（移植用户文件）。
- `release.yml` 只有 gate 作业，没有构建、打包与 `bin/x64` 产物检查；`wimlib-imagex`、`oscdimg` 不进产物时，引擎第 1 步会点名报缺，但没人拦在发版前。


