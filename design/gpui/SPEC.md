# BanaPE · Cobalt Porcelain GPUI 设计规格

本目录是界面层改用 GPUI 重写时的设计侧依据。视觉来源是 v14（`../ui-flow-v14.html`、`../../BanaPE/src/styles/main.css`、`../../BanaPE/src/App.vue`）；凡与 v14 网页实现冲突之处，以第 8 节的修订为准。

> **本文件的来历（2027-01-01 16:58:28 记，首记为推算时刻，按写盘时钟校正）。** 16:19 一次脚本改写把本文件清空，随后被替换操作删掉；它不是 git 仓、也没有备份。现在这份是从本次运行轨迹逐次读取与逐条编辑重放重建的。归属分两类：**整读**——§1–§7、§9、§10 的正文取自 16:00 前后的整读快照（`SPEC.base.md` 等六份候选，逐节相似度 ≥0.90）；**重写**——§8 第 46–48 条、§4.2 的 folio 段、§6.4 的内距段、§6.5 的键不搬段、归名段、§10 的写入规则、§11 恢复声明。逐节来源、相似度数值与自查结果见 `A:\tmp\stage5\SPEC.provenance.md`（表一 45 行、表二 7 行）；凡标注「重写」的条款未经复核前不要引用。

## 1. 不变量与边界

- 视觉语言不变：暖骨瓷底 `#F1EEE9`、暖纸轨 `#FAF8F4`、白瓷卡 + 暖棕细线、暖墨文字、唯一钴蓝 `#2350C8`；无渐变、无发光、无模糊。
- 窗口 1100×720，最小 800×550；无边框，自绘标题栏 48px 高（含 1px 底线）。
- 引导式流程：每步一问，推荐项默认选中，高级项折叠，主按钮写下一步动作名。
- 宽度三档：`>1040`、`≤1040`、`≤920`；窗口变宽时只切档位，不重排组件层级。
- 颜色只能取自 `tokens.rs`。新增颜色、改动色值都属于设计变更，不在实现里做。
- 图标沿用 24px 网格的线性图标：`1.6` 描边、圆头、圆角；共 46 个，路径数据从 `src/components/AppIcon.vue` 原样搬运。

## 2. 令牌

### 2.1 文件

- `gpui/tokens.rs`：GPUI 主题表，唯一来源。上半是 `main.css` `:root` 的 53 个变量：42 个颜色、4 组阴影、2 个圆角、1 条缓动、4 个字族，加按钮高 38 与时长；其中四个 `--warning*` 颜色按 §2.3 删掉（界面只有错误条一种提示形态），所以颜色常量是 **38 + `SURFACE_DROP`（不在 `:root` 里）= 39 个 `Rgba`**，应用侧另有三个派生别名 `ON_ACCENT_20` / `ON_ACCENT_28` / `TRANSPARENT`，属实现侧、不进设计源；`rgb()/rgba()` 构造 `gpui::Rgba`。下半是 CSS 变量之外的主题常量：断点枚举、间距刻度、字阶 `Role` 表、动效常量（含规则内局部变量 `--head-from` / `--stage-from` 的滑入偏移）、窗口度量（`WINDOW_W` / `WINDOW_H` / `WINDOW_MIN_W` / `WINDOW_MIN_H` / `CAPTION_H` / `CAPTION_BTN_W`）、外壳度量（`nav_width(bp)` 与 `cmd_*`）、按 `locale` 分族的解析（`Family::name` / `Family::fallbacks` / `Role::family_name`）与字重折叠（`fold_weight` / `Role::weight_folded`）。
- `gpui/tokens.json`：`:root` 53 个令牌的机器可读版，附每个令牌在 v14 CSS 的引用次数。
- `main.css` 全文件共 55 个自定义属性：53 个在 `:root`，2 个（`--head-from`、`--stage-from`）是跨页入场动画的规则内局部变量，已收入 `tokens.rs` 动效常量。

### 2.2 规则

- 视图代码不写裸色值，只引用 `tokens.rs` 常量。
- `ShadowLayer` 对应 `BoxShadow`：`color`、`offset = (x, y)`、`blur_radius = blur`、`spread_radius = spread`、`inset`；字段名以锁定的 gpui 版本为准。
- 圆角只取下列值：`0`（直角）、`7`（通知图标、方案标签、树箭头这类小方块 `RADIUS_CHIP`）、`8`（树行、语言弹层列表项 `RADIUS_ROW`）、`9`（瓷印、图标块、小按钮 `RADIUS_MARK`）、`10`（输入、按钮、下拉、开关 `RADIUS_SM`）、`14`（左轨当前步、紧凑方案行 `RADIUS_NAV`）、`16`（卡片 `RADIUS`，窄窗命令栏同值）、`18`（Wide / Compact 命令栏 `CMD_RADIUS`）、`999`（胶囊）、`50%`（圆点、单选记号、圆环）。
- 阴影只用 `SHADOW_CARD`（卡片）、`SHADOW_RAISE`（浮层 / 方案行悬停）、`SHADOW_DOCK`（命令栏托盘）、`SHADOW_BTN`（主按钮，含 1 层 inset 高光）。
- `SURFACE = #FFFFFF` 是卡的底色，其余五张卡（`4-building` / `4-ready` / `3-review` / `2-plans` / `settings`）实测均为此值。空态拖放卡是唯一例外：v14 `1-empty.png` 卡面实测 `#FCFBF8`，故单列 `SURFACE_DROP = #fcfbf8`，仅 `baseline:A01` 的空态拖放卡引用；`SURFACE` 不动，也不得与拖入悬停态（`ACCENT_SOFT` / `ACCENT_SOFT_BORDER`）混用。全仓只允许一处引用，超了由 `gate.py` 的 `drop surface guard` 判红。

### 2.3 未使用令牌

v14 CSS 零引用的 4 个：`ACCENT_TINT`、`WARNING`、`WARNING_BG`、`WARNING_BORDER`。二选一：接入为警告条（底 `WARNING_BG`、边 `WARNING_BORDER`、字 `WARNING_TEXT`），或连同常量删除；不允许并存。

**2027-01-01 实测：A04 那条警示条不是它们。** `v15-a04-error.png` 里 y 90–133 那条，主色 `#fdedea`（37,893 px）、边 `#f3c6c0`（1,908 px）、字 `#b42318`（94 px），正是 `ERROR_BG` / `ERROR_BORDER` / `ERROR_TEXT`；`ERROR` 只花在图标描边上（壳里 `.notice svg{color:var(--error)}`），`WARNING_BG` `#fdf3e1` 与 `WARNING_BORDER` `#efd9a8` 一像素都没出现。所以「警告条」这个形态在已交付的帧里根本不存在，只有「错误条」这一种。

结论按这个走：**本界面只有错误条一种提示形态**。新提示（`wizard.sourceDetachPending`，换源时 ISO 仍挂载）按 A04 的配方出 —— `ERROR_BG` 底、`ERROR_BORDER` 边、`ERROR_TEXT` 字、`ERROR` 描边，不为一个罕见分支另造第二种配色。`WARNING` / `WARNING_BG` / `WARNING_BORDER` / `WARNING_TEXT` 四个常量因此都没有活用户（`WARNING_TEXT` 虽未标 `unused`，代码零引用，与另外三条同类），四个一起走删除那一支；删常量属代码改动，已派实现侧（`theme.rs:80–83`），本文件只记结论。

### 2.4 对比度基线（WCAG 2.1 AA，平移后必须保持）

| 前景 / 背景 | 比值 |
|-|-|
| `ON_ACCENT` on `ACCENT` | 6.88 |
| `NAV_CURRENT_HINT` on `ACCENT` | 5.41 |
| `TEXT_2` on `BG` | 6.48 |
| `TEXT_MUTED` on `BG` | 4.78 |
| `ACCENT` on `ACCENT_SOFT` | 6.14 |
| `ON_ACCENT` on `ACCENT_STRONG` | 8.59 |
| `CHAPTER_INK` on `BG` | 1.74（仅装饰，不得承载信息） |

### 2.5 应用图标与品牌资产

标题栏那枚「瓷印」就是应用图标：平涂钴蓝圆角方块 + 白色衬线 `B`，与 26 px 品牌块同一图形，无渐变、无发光、无阴影、无第二色。

| 项 | 值 |
|-|-|
| 底 | `ACCENT` `#2350C8` 平涂，四角透明 |
| 圆角 | 大尺寸 = 0.269 × 边长（与 26 px 块 radius 7 同比例）；≤ 24 px 收为 0.16 × 边长 |
| 字形 | `Noto Serif SC` wght 900 的 `B`，`ON_ACCENT` `#FFFFFF` |
| 字高 | 墨高 = 0.47 × 边长；≤ 24 px 放大到 0.66 × 边长（否则 16 px 化成一团） |
| 尺寸集 | 16 / 20 / 24 / 32 / 40 / 48 / 64 / 96 / 128 / 256，打进一个 `.ico` |

- 生成脚本 `gpui/make_icon.py`（Pillow），产物落 `gpui/assets/brand/`：`app-icon-1024.png` 母版、`png/app-icon-<size>.png`、`banape.ico`。图标只由脚本产出，不手改二进制；换色或换字形改脚本重跑。
- 应用侧落位：`app/assets/brand/banape.ico`（窗口图标与 exe 资源同一份），PNG 母版留给以后的商店图标；不放 SVG。
- 标题栏品牌块是同一个印的小尺寸版（26 或 32 px、radius 7 / 9、`TEXT_15` serif bold），不是另一套图形。

## 3. 字体

### 3.1 角色与字族

`ko` 之外的四语（zh-CN / ja / en / ru）用 SC 两支；`ko` 换 KR 两支。分族不混合：思源宋体 / 黑体的 SC 版不含 Hangul，KR 版又不含简体字（见 3.2）。

| 用途 | zh-CN / ja / en / ru | ko | 回退（同序） |
|-|-|-|-|
| 页面大标题、方案名、章节序号、读盘数字、品牌字标、大号空态标题、关于页名称 | Noto Serif SC（`FONT_SERIF`） | Noto Serif KR（`FONT_SERIF_KO`） | SC 支 → Georgia → Times New Roman；KR 支 → Noto Serif SC → Georgia |
| 拉丁正文与标签 | Segoe UI Variable Text / Display（系统自带，不随包；`FONT_TEXT` / `FONT_DISPLAY`） | 同左 | Segoe UI → Noto Sans SC → 微软雅黑 |
| 中文 / 韩文正文 | Noto Sans SC（`FONT_SANS`） | Noto Sans KR（`FONT_SANS_KO`） | SC 支 → 微软雅黑；KR 支 → Noto Sans SC → 微软雅黑 |
| 路径、日志、计数、版本号、步骤标记、导航小标 | Cascadia Mono（`FONT_MONO`，系统自带） | 同左 | Consolas → 正文 CJK 族（`ko` 为 KR 再 SC） |

- `ko` 栈里 KR 在前、SC 在后：韩文界面下引擎日志、补丁文本仍是简体中文（见 3.5），KR 字体缺这 87 个简体字，没有 SC 回退就是方框。
- 等宽栈同理：Cascadia Mono / Consolas 都不含 CJK，日志里的中文必须按 `locale` 落到 `FONT_SANS` / `FONT_SANS_KO` 再 `FONT_SANS`。

### 3.2 随包（硬性）

- 四支子集必须编入二进制，在开窗前用 `cx.text_system().add_fonts(...)` 注册；不得依赖用户机器安装 Noto。输入要求 TTF/OTF 字节（`include_bytes!`）；woff2 不可用。

| 文件（`assets/fonts/`） | 族名（name 表 / `tokens.rs`） | 字节 | 字重轴 | 覆盖 |
|-|-|-|-|-|
| `BanaPE-NotoSerifSC-VF.ttf` | `Noto Serif SC` | 1,002,264 | wght 200–900 | en / ja / ru / zh-CN 与引擎文本 0 缺字（emoji 与 6 个符号除外） |
| `BanaPE-NotoSansSC-VF.ttf` | `Noto Sans SC` | 700,472 | wght 100–900 | 同上 |
| `BanaPE-NotoSerifKR-VF.ttf` | `Noto Serif KR` | 1,116,608 | wght（VF） | en / ko / ru 0 缺字；缺 223 个简体字（由 SC 回退补齐）与 6 个符号 |
| `BanaPE-NotoSansKR-VF.ttf` | `Noto Sans KR` | 671,728 | wght（VF） | 同上 |

- 字符集（`subset_fonts.py` 生成的并集，1,320 字）：5 份 `assets/i18n/*.json` 全部键与值、`assets/build-steps-three-state.json`、`EXTRA_CHARS`（标点、符号、圈号）、`../BanaPE-core` 下 `src/**/*.rs` 与 `patches/**/*.toml` 的全部非 ASCII 字符。重跑：`python gpui/subset_fonts.py`（需 fonttools，本机 4.69.1）。脚本输入除引擎目录外全在树内，重跑两次字节相同，故门禁只把 fonttools 版本差异当 SKIP；`CORE_DIR` 是唯一树外输入，2027-01-01 起缺失时打印 warning 并说明字符集不含引擎文案（不再静默跳过），门禁据此记 SKIP 而不是判红。四支 VF 合计 3,491,072 字节；SC 支不含 Hangul（309 字）、KR 支不含简体字（223 字），两者的并集才是全套。2027-01-01 因文案改（8 步 → 11 步）重切，较上一版少 `ユ`（SC）与 `ユ` / `티` / `틸`（KR）三个只出现在旧文案里的字符。
- `EXTRA_CHARS` 里的 `✔ ✕ ✖ ► ◄ ∙` 在 Noto 源字体中没有字形，切了也不会落在字体里（六支都是 6 个符号缺字形）；界面图形一律走 `assets/icons.json` 的路径，不靠这些字符上屏。
- emoji 不进子集：U+2705 / U+274C 不在任何 Noto 文本字体里，处理见 3.5。
- 族名：SC 两支 `nameID 1 / 16` 均为 `Noto Serif SC`、`Noto Sans SC`。KR 两支的 VF 原件 `nameID 1` 带默认实例后缀（`Noto Sans KR Thin`、`Noto Serif KR ExtraLight`）、默认实例是 Thin / ExtraLight；按 `nameID 16`（`Noto Serif KR` / `Noto Sans KR`）引用，或直接用下面的静态实例。
- 字重：v14 CSS 用到 450 / 500 / 550 / 600 / 650 / 700。GPUI 文本管线若不落到 `wght` 轴，用 `assets/fonts/static/` 的静态实例（`static_weights.py` 由四支 VF 切出 4 族 × 500 / 600 / 700 共 12 支，合计 6,164,172 字节）：`nameID 16` 为族名（`Noto Serif SC`）、`nameID 1` 为 `<族名> <Medium|SemiBold|Bold>`、`nameID 17` 为样式、`OS/2.usWeightClass` 与样式一致；550 与 650 归 600，450 归 500。改了子集字符后先重跑 `subset_fonts.py` 再重跑 `static_weights.py`。

### 3.3 字阶（v14 生效值，px）

下表同时在 `tokens.rs` 里以 `Role` 常量给出（`Family` 四值、`size`、`weight`、`line_height`、`tracking_em`、`clamp`），`Role::size_at(width)` 处理 `vw` 缩放；`≤920` 档的尺寸另给 `NARROW_*` 常量。

| 角色 | 尺寸 | 字重 | 行高 | 字距 em |
|-|-|-|-|-|
| 正文 `BODY` | 13.5 | 400 | 1.6 | 0 |
| 按钮 `BTN` / 输入 `INPUT` | 13.5 | 600 / 400 | 继承 | 0.005 / 0 |
| 普通页标题 `PAGE_TITLE` | 40（Narrow 26） | 600 | 1.22 | 0.002 |
| 跨页大标题 `SPREAD_PAGE_TITLE` | `clamp(34, 3.9vw, 44)`（Narrow 26） | 600 | 1.12（Narrow 1.15） | 0.005 |
| 章节序号 `CHAPTER_NO` | 96（Narrow 64） | 700 | 1.0 | -0.035 |
| 跨页章节序号 `SPREAD_CHAPTER_NO` | `clamp(132, 16.5vw, 196)`（Narrow 40；树模式 36、窄窗树模式 32） | 700 | 0.8（Narrow 1.0） | -0.045 |
| 方案名 `PLAN_NAME` / 序号 `PLAN_NO` | 21（Narrow 18）/ 34（Narrow 26） | 600 / 700 | 1.25 / 1.0 | 0.005 / -0.03 |
| 方案描述 `PLAN_DESC` / 事实列 `PLAN_META` | 12.5（Narrow 12）/ 12（Narrow 11） | 400 / 600 | 1.55 / 1.45 | 0 / 0.005 |
| 读盘 `PROGRESS_DIAL` / 结果 `PROGRESS_FIGURE` | 40（Narrow 30）/ 36（Narrow 34） | 600 | — / 1.0 | 0 / -0.03 |
| 品牌字标 `BRAND_MARK` / 名 `BRAND_NAME` / 版本 `BRAND_VERSION` | 18 / 16（Narrow 15）/ 10.5 | 700 / 700 / 600 | 1.0 / — / 1.4 | 0 / 0.012 / 0 |
| 栏首 folio `FOLIO_STEP` / 栏首章名 `FOLIO_NAME` | 15 / 12.5 | 700 / 550 | — | 0.05 / 0.12 |
| 章节小标 `CHAPTER_CAPTION` / 跨页 `SPREAD_CHAPTER_CAPTION` / 树模式 `TREE_CHAPTER_CAPTION` | 10 / 9.5 / 9（Narrow 8.5 / 8 / 8） | 600 | 1.0 | 0.22 / 0.24 / 0.24 |
| 语言胶囊 `LOCALE_NAME` | 12.5 | 550 | — | 0 |
| 命令栏状态 `CMD_STATUS` | 12.5 | 500 | — | 0 |
| 构建步骤名 `BUILD_STEP_NAME` | 12.5 | 550 | 1.35 | 0 |
| 左轨步骤名 `NAV_STEP_NAME` | 12 | 400 | 1.3 | 0 |
| 空态标题 `EMPTY_DROP_TITLE` / 就绪标题 `SOURCE_READY_TITLE` / 关于名 `ABOUT_NAME` | 21（Narrow 19）/ 19 / 27 | 600 | 继承 | 0.01 |
| 日志 `LOG` / 树标签 `TREE_LABEL` / 树计数 `TREE_COUNT` | 11.5 / 13.5 / 10.5 | 400 / 600 / 500 | 1.8 / — / — | 0 / -0.005 / 0 |
| 确认序号 `REVIEW_INDEX` / 日志空态标题 `LOG_EMPTY_TITLE` | 12.5 / 16 | 700 / 600 | — | 0.03 / 0.02 |
| 面包屑 `BREADCRUMB` | 11（Narrow 11） | 400 | 1.5 | 0 |

树模式页头的面包屑（`系统组件 › 输入法`）用 `BREADCRUMB`。它是字阶里唯一 11px 的一档，`view.rs` 不许写裸 `11.0`；分隔符 `›` 与两侧间隔由同一行的 `gap` 给出，不靠空格字符凑。

左轨小标（`.rail-head` 10 / 600）在拉丁语言用 0.18em 字距；中文、日文、韩文用 0.04em —— CJK 字宽本身就是满格，0.18em 会把六字标题挤成两行（日文「ワークフロー」在 92px 轨内放不下）。窄窗（`.rail-head` 9 / 600）同理：拉丁 0.16em、CJK 0.04em。**样张服从规则**：这一档曾出过 0.18em 的样张（A/B 组 19 张 zh 帧），2027-01-01 按规则重出，不留「规则与样张差 4px」的解释；要改规则得先有理由（0.18em 只服务拉丁大写小字这一条就是理由）。

**标题类键允许显式换行。** 标题类文案（`PAGE_TITLE`、`SPREAD_PAGE_TITLE`、`PLAN_NAME` 等单行标题档）可以在 i18n 值里带 `\n`，`\n` 只放在词组边界，不许落在词内、也不许落在助词或标点之前。渲染层按 `\n` 分行且不再二次折行（`white-space: pre-line`），并关掉 `text-wrap: balance` —— 断行位置由文案决定，不由引擎猜。已有的显式换行：ja `wizard.planTitle` = `機能セットを\n選択`（6 + 2）。没有 `\n` 的语言（en、ru）按容器在词边界折行，这是默认行为，不加特例。门禁可查两件事：每行字数不超过该档字阶在容器宽内的可容字数；任一行的首字不是助词或标点。

**正文类键不开 `\n`。** 标题是固定短文案，`\n` 只写一次不会变；正文是会改的翻译，往正文里塞 `\n` 等于把排版焊进文案，改一句话整块就错位。已知的孤行（ja `wizard.planDesc` 在 262 宽折 4 行、末行只剩「す。」）按观感问题受理，不改排版：消灭孤行只能改文案长度，属翻译层。也不加 `line-break: strict` —— 它管的是禁则（不能行首的小假名、标点），不管孤行，加了只会让人误以为问题已解决。

**`\n` 一律不许以任何形式落进 HTML。** 渲染器必须按部件显式决定，只有两种行为：分行（`<br>` 或拆块），或**无空白连接**（把换行与前后空白一起吃掉再填）。没有第三种「交给浏览器折」——HTML 会把换行折成一个空格，于是标题中间多一处假间隙（C08 实测墨宽 468 → 458）。判断归部件，不归文案：plans 页 h1 没有固定分栏，所以照 `\n` 分行（ja `機能セットを / 選択` 就是这么出的）；树页 h1 下方是固定 y 的分栏（详情栏 286–603 五语同值），行数一变整块就按语言错位，所以那处只能 join。写法落在 `render.py` 的占位符上：`@@key?br@@` 分行、`@@key?join@@` 无空白连接；值带 `\n` 而没写指令、或值不带 `\n` 却写了指令，渲染器都非零退出（它不是「默认行为」，是必须由壳写下的一句话）。

`—` 表示 CSS 未写行高，按继承 1.6 处理。未列入的零碎档位（大写小标 `nav-head-label` 10 → 8.5 等）逐条对照 v14 样式表，不另造档位。

### 3.4 字重折叠

v14 CSS 用到 450 / 500 / 550 / 600 / 650 / 700。随包字体若为静态实例，`Role::weight` 由 `Role::weight_folded()`（`tokens.rs` 的 `fold_weight`）折叠：450 → 500，550 → 600，650 → 600，其余原值。视图只调 `weight_folded()`，不各自写折叠规则。

### 3.5 引擎日志与补丁文本

引擎（`BanaPE-core`）有两类字符串会原样进界面，它们不在 i18n 键表里，也不随语言切换：

| 来源 | 现状 | GPUI 版规则 |
|-|-|-|
| 构建日志（`CoreEvent::BuildLog` / `BuildError` / `BuildStep`，如 `映射驱动器 (SUBST)`、`卸载注册表`、`提交 WIM 映像`、`警告: 加载补丁 … 失败`、`解析 TOML … 失败`、`管理员密码`、`壁纸路径`、`分辨率设置`、`网络托盘图标`） | 硬编码简体中文，五语下都是中文 | 日志区不翻译、不改写，按等宽角色渲染；字形由 3.2 的子集保证，`ko` 靠 KR → SC 回退。`log` / `detail` 是引擎输出，不进 i18n 守卫 |
| 日志里的 emoji（`src/api.rs`：`✅ {} completed`、`❌ {} failed: {}`、`✅ Build completed successfully!`） | U+2705 / U+274C，任何随包字体与 Consolas 都没有这两个字形 | 引擎侧改为无 emoji 的 ASCII 前缀：`[OK] {} completed`、`[FAILED] {} failed: {}`、`[OK] Build completed successfully!`。UI 不在渲染期替换；子集不收录 emoji |
| 补丁 TOML 的 `name` / `description`（如 `name="DSM 服务"`） | 中文单语，仅 zh-CN | 组件的名称与描述只从 i18n 取（`components.<id>.name` / `components.<id>.desc`，87 条），用于方案行、组件树、搜索与详情面板；TOML 的 `description` 不进界面，也不作为补丁的中文回退文案 |

### 3.6 界面图标（不走字体）

界面上的图形一律取 `assets/icons.json` 的路径（46 个，24 网格、1.6 描边、round cap/join），不以文字符号充当图标。原因有两条：v14 用的 `▤ ⚒ ▦ ▥ ▣ ✂ ◎ ▾ ❐ ✕ ⚙ ⓘ ♪ □` 这些符号在任何随包子集里都没有字形（干净 Windows 上就是方块），而且文字字形的抗锯齿会带子像素彩边，和某个字号绑死。

规则：数据表带图标**名**（`icon: "wrench"`），视图查表拿到路径再画，不在代码里写字面符号；字号即尺寸——路径按当前字号的 em 缩放（24 网格缩到 `text_size`），描边宽度按同一比例缩放，不另定图标尺寸表。

| 位置 | v14 / 现状符号 | 图标名 |
|-|-|-|
| 分类「系统组件」 | `▤` | `cpu` |
| 分类「驱动」 | `⚒` | `wrench` |
| 分类「应用」 | `▦` | `grid` |
| 分类「PE 素材」 | `▥` | `image` |
| 分类「音频」 | `♪` | `music` |
| 分类缺省回退 | `▦` | `grid` |
| 方案「精简」 | `✂` | `scissors` |
| 方案「日常」 | `▣` | `sparkle` |
| 方案「完整」 | `▦` | `box` |
| 语言胶囊左侧 | `◎` | `globe` |
| 语言胶囊下拉箭头 | `▾` | `chevron` |
| 窗口最大化 / 还原 | `□` / `❐` | `square` / `restore` |
| 窗口关闭 | `✕` | `x` |
| 左轨「设置」 | `⚙` | `gear` |
| 左轨「关于」 | `ⓘ` | `info` |
| 第 2 步激活分类徽标（钴蓝底 24） | `▤` | 同分类图标 |
| 安装源缺失警示条 | `✕` | `info` |

## 4. 版面

### 4.1 骨架

- 标题栏 48px：左「品牌（mark 框 32×32 圆角 9、字 `BRAND_MARK` 18 + name 16 宋体 + 版本 mono 胶囊 + 1px 竖线 + 产品副名 12.5；mark 框尺寸按 v14 目视对齐，未逐像素量）」、中「folio（步骤号 + 章名，纯装饰）`hidden`」、右「语言胶囊 + 窗口控制 3 键」。语言胶囊高 32px、距窗口按钮 10px；窗口按钮宽 46px、高撑满 47px，关闭按钮 hover `CAPTION_CLOSE_HOVER` / press `CAPTION_CLOSE_PRESS`，另两键 `CAPTION_HOVER` / `CAPTION_PRESS`。
- 拖动区只含品牌簇与居中 folio；语言胶囊与窗口按钮不在拖动区。窗口按钮挂原生命中区（Minimize / Maximize / Close），以保留 Snap Layouts 与双击最大化。
- 左轨 `BG_RAIL`：标「工作流程」（英文界面 `WORKFLOW`）+ 4 步 + 页脚两个辅助入口（设置、关于）；主区在 `BG` 上做跨页；底部悬浮命令栏用 `SHADOW_DOCK`，含状态点（`ready` / `error` / `building`）+ 状态文本 + 返回提示（如「先选择安装源，再继续」）+ 「上一步」与主按钮。
- 三块的分层：标题栏通栏；其下是「左轨（通高）」+「右列（工作区 + 命令栏）」。命令栏在右列内，不进左轨，两者相接的规则见 4.5。左轨通高，右轨 `border-right` 从标题栏一路画到窗口底边，中途不被命令栏压断。
- 辅助页（设置、测试、关于）为短页，在可用高度内垂直居中。
- **实测骨架数值**（`assets/v14/*.png` 逐行扫描，PIL；A 组像素对照以此为基准）：
  - 1120×740：左轨 0–92（发丝线落在 x 91）；内容区文字左缘 127、右缘 1088，宽 962；跨页左列 309、列距 25、右列卡宽 628；空态卡顶 172、高 368；命令栏 x 108–1104、y 662–726（§4.5）。
  - 800×600：左轨 0–76（发丝线 75）；单列内容 x 95–780，宽 686，右缘留 20；命令栏 x 86–790、y 530–590（§4.5）。
  - 卡片底色：非空态卡实测 rgb(255,255,255) = `SURFACE`；空态拖放卡实测 rgb(252,251,248) = `SURFACE_DROP`，两张不同，实现按各自令牌取色。

### 4.2 断点

| 档位 | 条件 | 来源 |
|-|-|-|
| Wide | 宽 > 1040 | 基础规则 |
| Compact | 921 ≤ 宽 ≤ 1040 | `@media (max-width: 1040px)` |
| Narrow | 宽 ≤ 920 | `@media (max-width: 920px)` |

实现方式：根视图按窗口宽算出档位枚举（`tokens.rs` 的 `BREAKPOINT_COMPACT = 1040`、`BREAKPOINT_NARROW = 920`、`Breakpoint::for_width(width)`），样式按枚举分支；没有媒体查询。标题栏在 Narrow 隐藏居中 folio。

**folio 的显隐只按档位：Narrow 藏，Wide / Compact 显示。** 承载它的是 `spread_folio_visible(bp)`，函数体就是 `bp != Breakpoint::Narrow`（只取档位，宽度不进函数）；设计侧镜像 `gpui/tokens.rs` 没有这个阈值（从未有过，只有 `BREAKPOINT_COMPACT` / `BREAKPOINT_NARROW` 与 `Breakpoint` 分档）。 判据不变：断点只三档，任何样式要按宽度走都必须先成为 `Breakpoint` 变体 + `BREAKPOINT_*` 常量，不许留在行内（这条阈值的判定过程与证据记在 §8 第 48 条）。`app.name` / `app.subtitle` 四语都不翻译、品牌簇右缘恒 299，标题栏的余就是这么来的；这两串一旦被翻译或变长，按第 48 条重测再决定要不要挡。

### 4.3 布局换算（v14 CSS 的全部 grid 列式，按层叠后生效值）

规则：`repeat(n, minmax(0,1fr))` → 横向 flex，子项 `flex_1().min_w(px(0))`；固定列 → 对应子项 `w(px(N)).flex_none()`；`minmax(a,b)` → `min_w(px(a))` 加对应 `w(percent(b))`；`auto` 列 → 自然宽度；`grid-template-rows: auto minmax(0,1fr)` → 纵向 flex，头 `flex_none()`、体 `flex_1().min_h(px(0))`。若锁定版本的 gpui 暴露 grid API，可直接按表内列式书写。

| 选择器 | Wide（基础） | Compact（≤1040） | Narrow（≤920） |
|-|-|-|-|
| `.page-spread .spread` | `minmax(240px,33%) 1fr` | 同 Wide | 单列，行 `auto 1fr` |
| `.page-spread.tree-mode .spread` | 单列，行 `auto 1fr` | 同 Wide | 同 Wide |
| `.spread>.page-head` | 纵向，内距 `34 26 22 34` | 内距 `28 22 18 28` | 单行，`min-height 52`，内距 `10 20`，下边发丝线 |
| `.spread .chapter-folio` | 静态，贴底左，纵向 `gap 6` | 同 Wide | 行内右置（`margin-left:auto`），横向 `gap 6` |
| `.spread .page-desc` | 显示 | 显示 | `display:none` |
| `.source-meta` | `repeat(2, 1fr)` | 同 Wide | 单列 |
| `.plans` | `repeat(3, 1fr)` | 同 Wide | 单列 |
| `.plans.compact` | `repeat(3, 1fr)` | 同 Wide | `repeat(3, 1fr)` |
| `.plan` | `38px 48px 1fr auto` | 同 Wide | `32px 40px 1fr auto` |
| `.plans.compact .plan`（含 hover / selected） | `28px 1fr auto auto` | 同 Wide | `26px 1fr auto auto` |
| `.components-split` | `1fr 340px` | `1fr 300px` | `1fr 224px` |
| `.build-grid` | 纵向 `flex`，`gap 12`（进度卡 `flex:none` + 日志卡 `flex:1`） | 同 Wide | 同 Wide，`gap 10` |
| `.build-steps` | `repeat(4, minmax(0,1fr))`，11 格 4 / 4 / 3，格高 60、无 `row-gap`（行 pitch 即 60） | 同 Wide | 同 Wide，格高 40 |
| `.kv-pad .kv-row` | `24px 1fr auto` | 同 Wide | 同 Wide |

断点外允许的 CSS 长度只有 `clamp()` 2 处（见 3.3）；`vw` 一律按窗口宽换算为 px。

左轨与命令栏的固定宽高不是 grid 列式，取值见 4.5 的 `nav_width(bp)` / `cmd_height(bp)` / `cmd_inset(bp)` / `cmd_bottom(bp)` / `cmd_radius(bp)`；标题栏 48、窗控按钮 46（Narrow 42）在 `CAPTION_H` / `CAPTION_BTN_W` / `CAPTION_BTN_W_NARROW`。

Narrow 报头（≤920）不叠成三行：`eyebrow`（10、字距 .1em、`::before` 14×2 钴蓝短横、`gap 6`）+ 标题（`NARROW_SPREAD_PAGE_TITLE` 26、行高 1.15、单行省略）+ 章节块（caption 8、序号 `NARROW_SPREAD_CHAPTER_NO` 40、行高 1）同行居中，`gap 8`，右缘贴内距；页面说明段隐藏。报头下边画发丝线，把报头与内容分开，取代宽档「说明段 + 左下大序号」的纵向构图。窄窗标题只有一个值 26（`PAGE_TITLE` 与 `SPREAD_PAGE_TITLE` 的 Narrow 档同值，长页短页共用），短页不另开低一档的值。

窄窗树模式详情栏 224 宽：详情标题降到 17 serif，允许折两行——21 在 224 里折两行是宽度的物理结果，压到 17 仍折，不再继续压；不裁字；内容高于栏高时按滚动裁切，末行停在卡内，不许溢出到命令栏。

Narrow 方案行：列 `32 40 1fr auto`、`min-height 98`、内距 `10 12`、圆角 14；序号 26、方案名 18、描述单行（12）、标签高 19（10.5）、事实列 11 且 `max-width 112`、右列宽 112。任一项放不下先收窄同级内容或省略文字，不得用裁切或盖住命令栏解决。

### 4.4 间距刻度

v14 CSS 的间距没有令牌化，`tokens.rs` 只收主力的偶数刻度：`SPACE_2 / 4 / 6 / 8 / 10 / 12 / 14 / 16 / 18 / 20 / 24 / 28 / 32`，外加 1px 发丝线 `HAIRLINE`。刻度外的值（3、5、7、9、11、13、15、17、22、26、30、34、36、38、40、42、44、54、70、78、88、132）只允许留在原属部件，不进通用间距；新布局用刻度值。


### 4.5 底部接缝（左轨 ↔ 命令栏）

v14 把命令栏横跨整个窗口（左右各 16px），于是它压在左轨上：左轨的 `border-right` 在命令栏顶边被截断，页脚「关于」白卡与命令栏白底上下叠成 8–10px 的一条窄缝，两组圆角（10 / 18）互不相干。这个接缝不成立。

GPUI 版规则：

- 左轨是通高列，`border_right(HAIRLINE, LINE)` 从标题栏下沿画到窗口底边，不做截断、不加渐隐。
- 命令栏只浮在工作区里：左边缘 = `nav_width + cmd_inset`，右边缘 = 窗口右边 − `cmd_inset`，底部 = `cmd_bottom`。它的四个圆角全部落在画布上，不压左轨。
- 左轨 `padding_bottom` 与命令栏 `cmd_bottom` 取同一值，页脚最后一个入口的底边与命令栏底边同处一条基线。

| 量 | Wide | Compact（≤1040） | Narrow（≤920） | `tokens.rs` |
|-|-|-|-|-|
| 左轨宽 | 92 | 88 | 76 | `nav_width(bp)` |
| 命令栏高 | 64 | 64 | 60 | `cmd_height(bp)` |
| 命令栏左/右内缩 | 16 | 16 | 10 | `cmd_inset(bp)` |
| 命令栏底距 | 14 | 14 | 10 | `cmd_bottom(bp)` |
| 命令栏圆角 | 18 | 18 | 16 | `cmd_radius(bp)` |
| 左轨 `padding_bottom` | 14 | 14 | 10 | `NAV_PAD_BOTTOM` |

- 1120×740 下：左轨 0–92，命令栏 x 108–1104、y 662–726；页脚入口宽 76（x 8–84），「关于」卡底边与命令栏底边同为 726，卡右缘到命令栏左缘 24px。
- 乔窗 800×600 下：左轨 0–76，命令栏 x 86–790、y 530–590。
- 页脚入口的白卡仍只在 active 态出现；它现在与命令栏同一水平带、左右分开，不再上下叠。命令栏内左侧状态胶囊随之从 x 122 起（`cmd_inset 16` + 内距 14）。

### 4.6 启动语言（默认跟随系统）

语言在开窗前解析一次，写进全局 `Locale`；运行期不轮询，系统语言改了要重启生效。

优先级从高到低：

| 顺序 | 来源 | 说明 |
|-|-|-|
| 1 | 环境变量 `BANAPE_LOCALE` | 取值 `en` / `zh-CN` / `ja` / `ko` / `ru`，其它值忽略；只给门禁、像素基线和排障用，不进设置界面 |
| 2 | `config.json` 的 `locale` 字段 | 用户显式选过的语言；缺省或 `null` 表示跟随系统 |
| 3 | 系统界面语言 | Windows `GetUserDefaultUILanguage`（不是区域格式）→ BCP-47 名，取主语言子标签按下表落地 |
| 4 | 兜底 | `en` |

| 系统主标签 | 落地 | 说明 |
|-|-|-|
| `zh` | `zh-CN` | 只发简体一套，`zh-Hant` / `zh-TW` / `zh-HK` 同样落到 `zh-CN` |
| `ja` | `ja` | |
| `ko` | `ko` | 字族同时切到 KR（3.1） |
| `ru` | `ru` | |
| `en` 与其余 | `en` | 未知语言一律英文，不做机翻 |

- 首帧前定值：不允许先按 `en` 排版再切到目标语言（会闪一次，且 `ko` 会先按 SC 字族排一遍）。
- 胶囊文字始终是当前解析出的语言名（如「简体中文」），跟随系统时也显示系统语言名，不显示「跟随系统」这四个字。
- 选择「跟随系统」= 把 `config.json` 的 `locale` 清成 `null`，立即按上表重算；选择具体语言 = 写入该标签，此后不再跟随系统。



## 5. 网页专有构造的替换

### 5.1 章节数字（首选实心，附录留字形描边备选）

- v14 用 `-webkit-text-stroke: 2px` 画 `.chapter-no`（`main.css` L738、L3715；树模式 1.5px，L4011、L4310）。GPUI 文本管线没有文字描边。
- **首选方案（全量实现直接用这个）**：实心 `CHAPTER_INK`（`#C7B49B`）serif 大字。
  - 角色：`SPREAD_CHAPTER_NO`（Serif 700、行高 0.8、字距 -0.045em、`clamp(132, 16.5vw, 196)`）；树模式用 `TREE_CHAPTER_NO_SIZE` 36、行高 1.0；普通 `.chapter-no`（96，Narrow 64）用 `CHAPTER_NO`，不带 `clamp`。
  - 颜色不变，对比 1.74:1 只作装饰：不进辅助技术树（`hidden`）、不可聚焦、不接收点击、不被读屏朗读。
  - 位置不变：跨页 left 栏 masthead 顶部，左对齐；字间距、行高、`clamp` 下限全部保持，版面不因改实心而调整。
  - `.chapter-folio`（64 / 42 / 24）本来就是实心 serif，无描边，不变。
- **附录（备选，不排期；尖刺有余力再评估，过了才换）**：
  - A 字形轮廓描边：数字不进文本节点；取字体子集 0–9 的字形轮廓生成矢量路径，`paint_path` 以 `CHAPTER_INK` 2px 描边（树模式 1.5px），按 `SPREAD_CHAPTER_NO` 尺寸缩放。
  - B+ 仿描边：`CHAPTER_INK` 文本画 8 份、各偏移 ±2px（上下左右与四对角），上面再叠一份 `BG` 填充的同位置文本挖空；仅限 ≥132px 的 `.chapter-no` 且背景为 `BG` 纸面，树模式 36px 不用。
  - 两者都不得改颜色、尺寸或位置；采用后须与 v14 截图逐字对齐，且仍然 `hidden`。

### 5.2 语言下拉（替代原生 `<select>`）

形状与尺寸（v14 `.locale`）：胶囊高 32、圆角 999、1px `LINE` 边、`SURFACE` 底、`TEXT_2` 文字；左内边距 10、右内边距 8、内容间距 6；`globe` 15 `TEXT_MUTED`、语言名 12.5 / 550、`chevron` 12 `TEXT_MUTED`（左移 -2）；距右窗控 10。宽度随语言名自适应（不设固定宽），五语实测上限 107px（简体中文 107、Русский 104、English 97.5、日本語 94.5、한국어 94.5）；标题栏右侧在 800 宽下仍余 415px。

状态表：

| 状态 | 视觉 | 进入 / 退出 |
|-|-|-|
| 静止 | 边 `LINE`、底 `SURFACE`、字 `TEXT_2`、图标 `TEXT_MUTED` | 默认 |
| 悬停 | 边 `LINE_INPUT`、底 `SURFACE`、字 `TEXT`，过渡 `DUR_BASE` | 指针进入 / 离开胶囊 |
| 焦点 / 展开中 | 边 `ACCENT` + 3px 外环 `ACCENT_RING`（v14 `:focus-within`）；展开时 `chevron` 旋转 180°（`DUR_BASE`） | Tab 进入、或展开期间保持；焦点离开还原 |
| 列表项 · 高亮 | 底 `SURFACE_2`、字 `TEXT` | 指针悬停或键盘移动 |
| 列表项 · 当前语言 | 底 `ACCENT_SOFT`、字 `ACCENT`、右侧 `check` 12 | 列表渲染时固定标当前值 |
| 列表项 · 跟随系统（当前生效） | 底 `ACCENT_SOFT`、字 `ACCENT`、右侧 `check` 12、下方 1px `LINE_SOFT` 分隔 | 只在 `config.locale` 为空时标，见 4.6 |
| 列表项 · 按下 | 底 `ACCENT_SOFT_BORDER` | 指针按下态 |

弹出层：锚在胶囊正下方 6px、右缘与胶囊对齐；宽 = max(胶囊宽, 六项中最宽的一条)，底 `SURFACE`、1px `LINE` 边、圆角 `RADIUS_SM`、`SHADOW_RAISE`、内边距 `SPACE_4`；每项高 32、左右内边距 `SPACE_10`、圆角 8、字号 12.5 / 550；6 项固定顺序：「跟随系统」（`locale.followSystem`，下方一条 `LINE_SOFT` 分隔）、English、简体中文、日本語、한국어、Русский；下方空间不足时向上翻，不超出窗口。

打开时高亮 = 当前语言（跟随系统时高亮第一项）。

键位表：

| 键 | 闭合（焦点在胶囊） | 展开（焦点在列表） |
|-|-|-|
| `Enter` / `Space` / `Alt+Down` | 打开，初始高亮 = 当前语言 | 选中高亮项并关闭 |
| `Down` / `Up` | 直接切到下一个 / 上一个语言（到端回绕），立即生效、不展开 | 高亮下移 / 上移（回绕） |
| `Home` / `End` | — | 高亮第一项 / 最后一项 |
| `Esc` | — | 关闭，不改值，焦点留胶囊 |
| `Tab` / `Shift+Tab` | 焦点移到相邻控件 | 先关闭（不改值），再正常移焦 |
| 指针点胶囊 | 开 / 合切换 | 同左 |
| 指针点选项 | — | 选中并关闭 |
| 指针点外部 | — | 关闭，不改值 |

- 选中后：立即 `setLocale`，关闭列表，焦点留胶囊；同一语言不重复设置，不重建窗口、标题栏不抖动。
- 选中「跟随系统」后同样立即生效：按 4.6 重算并更新胶囊文字。
- 指针点击外部关闭时，被点的控件照常拿到自己的点击；Esc 只关列表不关窗口。
- 辅助技术语义见 7.5（`expanded` + `has_popup`）。**菜单行必须可激活**（2027-01-01 裁定）：读屏等辅助技术要能选中某一行，因此每行是 `Role::Button`（读屏念「语言：<名称>，已选中 / 未选中」，当前项带 pressed/selected 状态），点击/激活动作走 `on_click` 同一处理；键盘路径按上表（开菜单焦点进当前项，上下、Home/End 移高亮，Enter/Space 选中，Esc 关并还焦点给胶囊）；高亮行是 1px `ACCENT` 细边，不新增颜色或字号档。
- 版本徽标带构建时间戳（2027-01-01 裁定）：标题栏品牌区 `BRAND_VERSION`（Mono 10.5 / 600）显示 `v0.1.0 · 0101.1704`，` · ` 后八位来自**编译时环境变量** `BANAPE_BUILD_STAMP`（形如 `0101.1704`，由打包命令在编译前设置），代码用 `option_env!` 读；**未设置时只显示 `v0.1.0`**，不补位、不写 `dev`。与 `v0.1.0` 同字号同色同行；用途是肉眼区分手上跑的是哪一支 exe，正式构建也保留。硬约束：不许写 `build.rs`、不许运行时取 `SystemTime::now()`（可复现构建，且 exe 本不知道自己何时被编译）。

### 5.3 三态分支开关

- 三态：开（分支内全开）、关（全关）、混（部分开）。
- 形状与色：沿用 `.tree-branch` 开关的尺寸与圆角（半高胶囊），开 `ACCENT`，混 `ACCENT` 但滑块为横线且底为 `ACCENT_SOFT_BORDER`，关 `LINE_STRONG`；滑块 `SURFACE`。
- 不可用分支（锁定项）整体 45% 不透明度并禁用点击。

### 5.4 滚动条

- 以 `main.css` 5 处 `::-webkit-scrollbar` 规则为准自绘：覆盖式不占宽、细 thumb、悬停加深。
- 组件库自带滚动条可用，但轨道透明、thumb 取 `LINE_STRONG`（悬停 `LINE_INPUT_HOVER`）、宽 ≤ 10px；列表底部不出现系统箭头。

### 5.5 动效

| 名称 | v14 定义（`tokens.rs` 常量） | GPUI 规则 |
|-|-|-|
| `pageEnter` | 0.28s `EASE` both；opacity 0→1，`translateY(10px→0)`（`PAGE_ENTER_MS` / `PAGE_ENTER_OFFSET_Y`） | 步骤切换时对页面根做透明度 + 10px 垂直落位 |
| `spreadHeadIn` | 0.24s `EASE` both；`translateX(∓22px→0)`（`SPREAD_HEAD_IN_MS` / `SPREAD_HEAD_FROM_*`） | 跨页头部横向滑入；下一步为 -22，上一步为 +22 |
| `spreadStageIn` | 0.26s `EASE` + 0.02s 延迟 both；`translateX(±26px→0)`（`SPREAD_STAGE_IN_MS` / `SPREAD_STAGE_IN_DELAY_MS` / `SPREAD_STAGE_FROM_*`） | 跨页主体滑入；下一步为 +26，上一步为 -26，不叠加缩放 |
| `spin` | 0.8s linear infinite（`SPIN_MS`） | 构建中主按钮小 spinner |
| `pulse` | 1.6s ease-in-out infinite；opacity 1→0.35→1（`PULSE_MS` / `PULSE_MIN_OPACITY`） | 状态点 `building` 态 |
| 过渡 | 颜色 / 边框 / 阴影 0.15s，位移 0.18s，hover 换色 0.12s（`DUR_FAST` / `DUR_BASE` / `DUR_SLOW`）；完成封面一类大范围换色 0.3s（`STATE_SWAP_MS`） | 颜色 / 边框 / 阴影 `DUR_BASE`，位移 `DUR_SLOW`，hover 颜色 `DUR_FAST`，状态切换 `STATE_SWAP_MS` |
| 进度弧 | `stroke-dashoffset` 0.12s linear（`PROGRESS_ARC_MS`） | 进度环角度变化用 120ms 线性 |

- 减动效（`prefers-reduced-motion: reduce`，v14 见 `main.css` L3506）：
  - 判定来源：系统「动画效果」开关。Windows 读 `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)` 并在 `WM_SETTINGCHANGE`（`SPI_SETCLIENTAREAANIMATION`）变化时刷新；其余平台读各自的无障碍动效偏好。读取失败按「不减弱」处理。
  - 开启后的规则：
    | 项 | 减动效时 |
    | `pageEnter` / `spreadHeadIn` / `spreadStageIn` | 不做：页面直接切换，无位移、无淡入 |
    | `spin` | 不转：spinner 静止显示 |
    | `pulse` | 不闪：状态点常亮 `1.0` |
    | 进度弧 `PROGRESS_ARC_MS` | 0：直接跳到目标角度 |
    | 全部过渡 `DUR_FAST` / `DUR_BASE` / `DUR_SLOW` / `STATE_SWAP_MS` | 0 |
    | 语言胶囊 `chevron` 旋转、hover 位移动效 | 0 |
  - 减动效只去掉时间维度，不去掉状态：状态色、三态开关形状差异、进度数字、焦点环全部保留。
  - 运行中切换开关立即生效：正在播的动画跳到终态，之后的动画不再启动。

### 5.6 焦点环

- `:focus-visible` → 2px 实线 `ACCENT` 外环，offset 2px；仅键盘 / 辅助技术触发时出现，指针点击不出现；不得被 `overflow` 裁切。

### 5.7 伪元素

- v14 的 33 处 `::before` / `::after` 一律改成显式子节点（节点数可控，不做 z-index hack）；纯几何装饰（三角箭头、圆点、分隔线）可用 `canvas` 画。`.plan-meta::before`、`.kv-row::before` 的 serif 装饰字是内容节点，不是伪元素。

## 6. 界面清单

### 6.1 步骤 1 · 安装源（跨页）

- 空态：居中投放区（`empty-drop`）+「选择源…」主按钮（`wizard.pickSourceBtn`，可选项是 ISO 文件或文件夹，不叫「选择文件夹」）；投放区卡底 `SURFACE_DROP`，边框 1px 虚线 `ACCENT_SOFT_BORDER`（`#c3cff5`，3 on / 1 off）；拖入悬停只把底换成 `ACCENT_SOFT`，边框宽度与虚线节奏不变。
- 已选：左侧 masthead（章节号 + 标题 + 说明），右侧 `source-ready` 卡（就绪标题 19 serif）+ `source-meta` 键值对（`dd.mono` 等宽）+ 可更换来源的次按钮。
- 错误：顶部 `notice notice-error`（图标 `info`，见 3.6；文案按缺的文件取 `wizard.sourceMissing`（缺 `sources\install.wim`）/ `wizard.sourceMissingBoot`（缺 `sources\boot.wim`）/ `wizard.sourceMissingBoth`（两者都缺）/ `wizard.sourceMissingFolder`（文件夹打不开），每条文案点名缺的是哪个），不弹模态。
- 接受两种来源，都归结为「含 `sources\install.wim` 与 `sources\boot.wim` 的根目录」：已挂载的盘符根（`F:\`）或解包后的 `sources\` 上级目录；直接选或拖入 `.iso` 也合法，由界面挂载成盘符再用（流程见下条）。选完立刻校验 `sources\install.wim` 与 `sources\boot.wim` 两者，缺任一个都走上面的警示条（图标 `info`，见 3.6）并点名缺的文件；构建启动后引擎才报 `boot.wim not found`（`engine\builder.rs` 第 2 步直接 `join("sources").join("boot.wim")`，缺失即 `return Err`）属于漏校验。选的文件夹是 `sources\` 本身不算合法根：引擎在所选文件夹下再拼 `sources\`。
- ISO 直选与挂载（以实现为准，`app/src/iso.rs`）：选源 → 若是 `.iso`（`is_iso`）→ 提权挂载（`Elevation::Prompt`：`Start-Process -Verb RunAs` 起一个隐藏子进程跑 `Mount-DiskImage`，**每次挂载弹一次 UAC**，不是常驻管理员；同一张 ISO 已挂载时复用已有盘符，不再弹）→ 轮询盘符（40 × 150 ms，之后再用只读查询兜一次）→ 引擎从该盘符读 `sources\boot.wim`。挂载失败按具体错误报：`wizard.sourceMountFailed` 只给不含原因的中性句（「ISO 未能挂载。」），PowerShell / `iso.rs` 的真实原因进日志，底栏结论取那条错误（§8 第 116 / 118 条）。**只有错误码确是权限类（`0x80070005` / `E_ACCESSDENIED`）才允许出现「需要管理员权限」字样**——盘符轮询没赶上卷出现也会走这条键，那时说权限就是把方向指错。本族规则与 §6.3 的「界面说的路径必须是引擎回报的路径」同源：界面不许说它不知道的事。
- 卸载是静默的（`Elevation::Silent`：一条不带任何提权动词的 `Dismount-DiskImage`，不重试、不弹 UAC），调用点只有换源（`app.rs:1052`，`release_mounted_iso`）与关窗（`app.rs:1404`，`impl Drop`）。**静默失败会把映像留着**：被拒（没有管理员令牌或卷仍被占用）时 `unmount` 返回 `StillMounted`、只往 stderr 写一行警告，两个调用点都丢弃返回值，界面没有任何键承接。所以文案既不能写「总会卸载干净」，也不能承诺卸载失败会告诉用户。覆盖与不覆盖见下表。
- 卸载覆盖表：

| 时机 | 覆盖 | 代码位置与后果 |
|-|-|-|
| 换源 | 是 | `app.rs:1052` `release_mounted_iso`，`Elevation::Silent`，在后台线程里卸载 |
| 关窗 | 是 | `app.rs:1404` `impl Drop`，`Elevation::Silent`，随进程退出同步等待 |
| 静默卸载被拒（无管理员令牌，或卷仍被占用） | 否 | `iso.rs:245` 只有 `eprintln!`。全仓没有日志子系统（三处 `eprintln!`：`main.rs:57` / `main.rs:61` / `iso.rs:245`），GUI 用户看不到这行；映像留在挂载态、盘符被占，需用户在资源管理器里卸载或重启后自动消失。**不新增日志子系统**——为一个只在被拒时出现的洞造 logging 不值 |
| 崩溃 / 任务管理器结束 | 否 | 进程被强杀时不执行 `Drop`，映像留挂载，同上无提示 |
| 构建中被拔盘 | 否 | 盘符消失，引擎报读失败，卸载自然无从谈起；界面只走既有的错误路径 |

- **两个提权点，契约写死：一次构建会话合计 2 次 UAC（挂载 1 + 构建前重启用 1），关窗路径 0 次。**
  - 挂载：每次挂载一次，不是「首次」——写「首次」会让换第二张 ISO 的用户以为不会再弹（文案见 §8 第 35 条）。
  - 构建前自我提权重启（`elevation.rs` 的 `RESUME_FLAG = "--resume-build"`、`app.rs` 的 `relaunch_for_build` / `resume_build`）：写 resume 文件 → 打一条日志 → 提权重启 → 关原窗口；被拒或启动失败时原窗口留着，并在日志里说原因。恢复回来读 resumes 文件并删掉它（`take_resume`），所以下次普通启动不会再恢复旧向导。
- **恢复成功不自动开跑（台账 114）。** 恢复回来停在**第 3 步**：摘要位显示已恢复的源与输出目录，由用户再点一次「开始构建」才走。SPEC 里不许写「恢复后自动继续构建」「重启后自动接着跑」这类句子（`app.rs` 恢复完直接 `start_build` 的那行要删）。一句话理由：resume 文件在 UAC 窗口里同用户可写（CWE-367），自动开跑等于放弃唯一一次让人核对「实际要写哪里」的机会。
- 四种恢复状态的落位（键留在 `log` 段，段名只表示文案归属，不表示显示位置）：

| 状态 | 键 | 显示位置 | 需要动作 |
| --- | --- | --- | --- |
| 提权被拒 | `log.adminDeclined`（带 `{error}`） | 步骤 3 顶部警示条，`ERROR_BG` / `ERROR_BORDER` / `ERROR_TEXT` | 是：关掉外部程序或点「重试」 |
| 提权启动失败 / resume 文件缺失 | `log.adminUnavailable` | 同一条警示条，替换文案 | 是：回步骤 1 重选源 |
| 即将重启并请求 UAC | `log.adminRequired` | 步骤 3 的摘要位（不是日志区） | 否，告知 |
| 恢复成功 | `log.adminResumeDetails`（带 `{source}` / `{output}` / `{boot}` 三个占位） | 日志区第一行 | 否 |

- 恢复后源文件夹已被删这类「日志里说不清」的状态，走既有的步骤 1 错误路径（`sourceMissingFolder` 那一组），不新开键。
- 「映像 N」下拉的项数取自 `boot.wim` 的映像数（引擎 `wim_get_info`），不是硬编码 2；单映像的源（例如只含 `Microsoft Windows PE (x64)` 的测试 ISO）显示为 1 且不可切换，不显示空下拉。

### 6.2 步骤 2 · 功能方案（跨页 / 树模式）

- 方案行（预设）：序号（`.plan-no`，盒宽 43 / 字号 34 serif）+ 图标块 36 + 方案名（21 serif）+ 描述 + 事实列（组件数、体积；正文族 + `tabular-nums`，12 / 600，定宽 142、右对齐、单行不折，见第 8 节第 3 条）+ 单选记 `choice-radio`；三态：默认 / hover（`SHADOW_RAISE`）/ 选中（整行 `ACCENT` 实底 + `ON_ACCENT` 字 + `SHADOW_RAISE`）。
- 方案行是六个直接子项排成一行，没有 `.plan-foot` 包裹层（`a05-plans.html:99` 的 `gap:0` 与 `:188-223` 的标记）：序号盒 43 → 图标块 36 → 方案名块（`margin-left:26`）→ 事实列 142 定宽、右对齐、12 / 600 → 单选 20（`margin-left:14`、边框 1.5）→ 进入键 22（`margin-left:14`、图标 15）。Narrow 依次 32 / 40 / 12（`margin-left`）/ 112 / 22（`margin-left:8`、边框 1.0）/ 26（`margin-left:8`、图标 13）。事实列上那个 116 px 的 `max-width` 已删（`PLAN_META_MAX_W` 退役）：142 定宽之后它只剩裁字这一个后果。
- 行高：`min-height` 124（Narrow 98，决定 43.5）；序号盒 43（Narrow 32）里是 34 / 26 serif，图标块 36（Narrow 40）、方案名 21（Narrow 18）。内容高于行高时行要长高，不得裁切。
- 标签行（`.tags`）只在描述之下排一行，不折行、不裁字：先按方案名余下的可用宽度留出计数片 `+N`，再从左到右放分类名，放不下就只剩计数片。宽档可用宽度 = 628 − 1 − 1（左右边框）− 20 − 18（内距）− 43 − 36 − 26 − 142 − 14 − 20 − 14 − 22 = **271px**（1120×740 headless 实测 `.plan-main` 盒宽 271）；窄档按同一算式 = 卡宽 − 286（旧文的 224 对应卡宽 510，这个前提本轮不动，窄档无壳可测）。`+N` 是「没显示的名字数 + 事实列里没展开的条数」，不是装饰。
- 自定义行展开后进入树模式：`.page-head` 收紧（标题 24、章节号 36），主体整宽；左树右详情（`.components-split`）。
- 组件树：顶部 `tree-root-label` + 计数（`n/m` mono）+ 展开全部 / 折叠全部两键；9 个分类 → 5 个系统分组 → 87 个叶；每层三态分支开关 + 行内计数；叶行自己的开关；搜索框过滤（`tree-tools`）；右侧详情栏：`detail-title h2` 17 + 描述。
- 自定义提示条：`notice notice-info plan-custom`（`sliders` 图标 + 说明）。
- 详情栏的「该组件的作用」条目（`dsec`）在 i18n 里没有键：`components.json` 里 87 个组件每个只带 `features_zh` 三条中文（合计 261 条，是 v14 手写的中文，没有 locale 维度），照它抄进五语等于把中文示例当译文。五语帧（C06–C10）因此只画键支撑内容（面包屑、`h2` 名称、分类 chip、启用态、描述、技术信息），不画条目列表。A07 保持原样不动。
- **未解项（已裁：暂不补键）**：条目要落地得先有源，二选一 —— ① 给 `components.json` 每个组件补 `features` 的五语字段；② 按 `components.<id>.features[0..2]` 进 i18n（**推算**：87 × 3 × 5 = 1,305 个叶子，键表会从 411 涨到 1,716——这两个数是 87 × 3 × 5 加现有 411 算出来的，盘上没有 1,305 条译本可数）。两条都卡在同一件事上：261 条只有中文，四语译本不存在；落键只能是四语留空（门禁查空值即红）或四语抄中文（界面里是假翻译）。所以现在补，缺口作为已量化的未解项留着；翻译到位后一次落 1,305 叶，走 ② 的 i18n 路线（键表 411 → 1,716，同一推算），不给 `components.json` 开第二条文案轨（§8 第 33 条）。补齐之前条目区不画，也不许拿 `features_zh` 直出中文充数。派生来源只能是组件自己的 `source_desc` / `features_zh`，不许凭空写文案。

### 6.3 步骤 3 · 确认

- **界面说的路径必须是引擎回报的路径（规则，不是文案）。** 输出目录按引擎回报的真实路径显示，工厂根由 `output_dir` 配置决定、不取 `current_dir()`；界面侧自己选的 `output_path` 不能当结果报给用户。第 3 步与完成页的具体句式等 core 的 `output_dir` 与回报路径落地后再定，这轮不改帧、不自拟「已保存到 …」的新句子。
- 摘要卡：整张卡顶边 3px `ACCENT` 横线，y 139–141（卡本体 136–573，628 宽）；横线是卡的一部分，不是浮在卡外的装饰条，圆角由卡的 `overflow:hidden` 裁掉两端。
- 卡内四段按 54 / 88 / 80 / 161 高（v14 分界 196 / 285 / 366）：第一段 54 是卡标题行「本次构建」，第二、三段是前两条摘要行，第四段 161 是「保存位置」行（分段 + 说明 + 等宽输入框，所以它最高）。行内距按各段高度差分算，首段贴顶、末段贴底，不做等距。
- 每行：`review-index` serif 序号 + 图标块 32 + 标签 11 + 值 13.5/600（路径用 mono 12.5）+ 右侧「更改」12/600 `ACCENT`。第三行右侧是 ISO / USB 分段（10 圆角、选中实底 `ACCENT`），下面是说明 12 `TEXT_MUTED` 与等宽输出目录输入框 + 「浏览…」次按钮。
- 页脚条：高 46，`SURFACE_2` 底 + 上发丝线，左侧 `info` 图标 + 12 说明；主按钮「开始构建」在命令栏，不在卡内。

### 6.4 步骤 4 · 构建

- 版面自上而下三段：`stage-build`（`gap 12`）→ 进度卡（`flex:none`）→ 日志卡（`flex:1`）。`build-grid` 在构建页是纵向容器（`flex-direction:column`，`gap 12`），不是左右两栏；v14 早期稿的 `360px 1fr` 列式已废。
- 进度卡：内距 `14 15 2`（宽档壳；窄档 `10 14 4`，见下条）、`gap 12`、`flex:none`。上半 `progress-top`（`gap 18`）：进度环 116×116（`paint_path` 画弧，轨道 `LINE_SOFT`，进度 `ACCENT`）+ 环心数字 40 serif + 单位 13 + 当前步文案 14 + 说明 13；下半 `build-steps`。
- `build-steps`：**11 步，四列网格 `repeat(4, minmax(0,1fr))`，4 / 4 / 3**，上边发丝线在外、线内 `padding-top 0`（窄档 7）、线上 `margin-top 8`（窄档 6），**无 `row-gap`**（读数：`v15-a10-building` 线 y 211 → 首格勾号墨顶 213、数字墨顶 218；`v15-b04-building` 线 231 → 240 / 245。线到勾号 2 / 9 px，减 1 px 字形内边即 pad 0 / 7。上一元素墨底到线 47 / 31 px 随卡片自身内距走，不是外边距，不作判据）：格高固定 60（窄档 40），行 pitch 就是格高——`v15-a10-building` 首列三行标记 218 / 277 / 337（59–60），`v15-b04-building` 244 / 284 / 324（40）。`row-gap 14 / 10` 与「行距由内容决定，单行 36–38、折行那行 53」都作废：前者只出现在 `templates/build-steps.html` 那张样张上，后者是撤掉格高那一步的产物，格高一回来就没有这回事。列距 0。每格 `flex-direction:column`、`align-items:flex-start`、`gap 2`（窄档 3）、`height 60`（窄 40）、`padding 0 12px 0 0`、右边一条发丝线；每行末格与最后一格无右边线、无右内距，第 3 行第 4 格留空不占位。**样张不是应用实例**：`templates/build-steps.html`（672×520，只给人看部件，BanaPE 从不显示它）量的是卡内解剖，保留自己的 `gap 7` + 上内距 2 + `padding 0 12px 0 0`（无固定格高）、自带的 `row-gap 14` 与卡内距 `16 22 14`；应用侧的 `gap 2`（窄 3）与 `height 60`（窄 40）**不进样张**，样张那套值也不进应用（台账 147 第五条）。格内只有两件：状态标记（待执行 `HAIRLINE` 圆 + `TEXT_MUTED` 序号 / 进行中 spinner / 完成 check / 失败 x）+ 名字 12.5/600、`line-height 1.3`（`tokens.rs` 的 `BUILD_STEP_NAME_LINE_HEIGHT`；1.35 是撤格高那一步的旧值，两行墨高 32.5 才是实测）。**格内没有副文案**（台账 144 第四条）：三态已由标记唯一编码，运行中的整句在卡头走 `wizard.buildPhase`，同一件事写两遍正是它在挤名字。名字 `white-space:normal` 折行，不设 `overflow:hidden`、不出现省略号；60 装得下两行（标记 14 + gap 2 + 2 × 16.25 = 48.5；行高 = 12.5 × 1.3）。先前写的 2 × 16.9 ≈ 49.8 作废：16.9 按字号 13 才算得出，字号是 12.5。实测折行那格两行墨带 ja 235–245 / 251–261、ru 236–247 / 251–260，末行离下一行格顶 270 还有 9–10 px。**格高不动**（台账 144 第三条由秘书撤回：改 auto 会把卡高改掉、吃掉两卡间距）。名字位两档不同、不许混用，同一定义：**格右内缘到名字起笔 = 右格线 − 1px 格线 − 12 右内距**。**宽档 136**（由盒算：卡 628 → 内容 596 = 628 − 2 边框 − 30 内距（15 + 15）→ 每列 149 = 596 ÷ 4，帧上格线 625 / 774 / 923 同为 149 → 名字位 136 = 149 − 1px 格线 − 12 右内距；**容量由盒算、不由墨算**，墨迹只作 sanity：`v15-a10-building` 第 1 行四格起笔 477 / 626 / 777 / 925，第 3、4 列的墨差属字形左侧 bearing，不进定值。先前报的 134 与「每列按 598 ÷ 4 算」的那版一并作废：598 是漏扣两条 1px 边框的结果，596 ÷ 4 才是 149。）、**窄档 150.75**（卡 685 → 内宽 655 → 每列 163.75 − 12 − 1）。
- 步骤序号与文案是引擎真值：名字与权重来自 `BanaPE-core/src/engine/builder.rs` 的 `BUILD_STEPS`，五语名字与三态文案由 `gpui/build_steps.py` 生成，见 8 第 2 条。第 4 步引擎名为「映射驱动器 (SUBST)」，界面名去掉 `(SUBST)` 后缀。
- 进度权重为引擎原值（合计 100）：2 / 3 / 10 / 1 / 2 / 60 / 2 / 1 / 10 / 5 / 4，累计起点 0 / 2 / 5 / 15 / 16 / 18 / 78 / 80 / 81 / 91 / 96，终点 2 / 5 / 15 / 16 / 18 / 78 / 80 / 81 / 91 / 96 / 100。
- 进度的口径（对引擎两侧都成立）：第 k 步**运行中**显示的是「已完成权重和」，即累计起点值；该步跑完才跳到它的累计终点。只有第 6 步（应用补丁，权重 60）内部按补丁序数插值 18 → 78，其余 10 步没有踏进度。界面只读 `BuildProgress.percent`，不自己按步号折算，也不给某一步补动画。「第 N/11 步」与格内状态由 `BuildStep.index` 决定，两者可能不同步（第 6 步占 60%，环会长时间停在同一格）。
- 日志卡：`flex:1`，卡头 `min-height 48`、内距 `8 18`，日志体 `padding 12 14 14`（等宽 `log`，空态为 `log-empty-title` 16 serif + 说明）。
- 完成态：整卡钴蓝封面（`ACCENT` 实底 + `ON_ACCENT` 字），全流程唯一一次大面积实底；格内已完成标记为白底钴蓝勾、名字白（格内无副文案，见上条）；`progress-figure` 36 结果数字 + 输出位置。**11 步里没有「完成」这一步**：`BuildComplete { success: true }` 到达时全部 11 格转 done、环为 100、当前步文案换成完成语，不再把游标跳到某个虚设的末步。
- 构建中命令栏主按钮显示 spinner + 当前动作文案，禁止重复触发。
- **进度卡里那行阶段文案走一个键**：`wizard.buildPhase`，模板按语言各写一条，`{current}` / `{total}` 保留占位符（zh「第 {current} / {total} 步 · 保持 BanaPE 打开」，其余四语按各自说法）。不许在渲染层用 `stepOf` + `buildDescRunning` 拼 —— 拼出来的 zh 是「第 3 步，共 11 步 · 正在构建，请保持 BanaPE 打开」，比设计稿长一截、语气也不同，等于每次都要重新审拼装结果。完成态那行用 `wizard.doneHint`（产物路径），不另开键。
- 屏内压缩形态（740 高窗口放得下两个卡才成立）：`build-grid` 共 628 宽，进度卡 `padding 14 15 2`、日志卡 `padding 6 0 0`、两卡间距 = CSS `gap` **16**（宽）／**10**（窄），这是 app 要镜像的唯一数值、整列 `align-self:center` 居中。**卡高回到定值**（2027-01-01 18:17 取钟，本机钟，格高恢复 60 后重测）：宽档进度卡内 75–391（高 317，zh / ja / ru 三者同数，不再因语种而异）、日志卡内 414–635（高 222）；两卡的投影各占约 2 行，像素带（卡框 392 与 413 之间 20 行、白填 391 与 414 之间 22 行）**不许拿来反推 gap**，间距只有一个数：16。窄窗 `v15-b04-building` 进度卡内 129–360（高 232）、日志卡内 377–524（高 238），间距 10（同一定义）。撤格高那一步量到的「zh 248 / ja·ru 264、随内容撑、zh 370–591 / ja·ru 378–599」随格高恢复作废：卡高不因语种变，折行那格只是格的内部多了一行字。日志卡硬约束照旧：日志体只显示整数行、裁切必须落在行边界（判定可测：末行墨底到体底之间没有墨迹），**体高 = 上下内距 + 整数 × pitch**，宽窗 7 行 / pitch 20（`v15-a10-building` 墨带 477–488 / 497–509 / 517–528 / 537–548 / 557–568 / 577–588 / 597–608）、窄窗 4 行 / pitch 21（`v15-b04-building` 430–439 / 451–460 / 472–481 / 493–502），要加行数改体高、不改行高。窄窗：686 宽、进度环 88（数字 28）、卡内距 `10 14 4`、整列 `margin-top 14`。
- 就绪态（`4-ready`）：环不画弧，环心换 20 serif「就绪」，状态点用 `LINE_STRONG` 灰点 + 「尚未开始」14/600，说明文案为「点右下角「开始构建」，依次执行 11 个步骤。」；11 格全为待执行，命令栏状态点 `SUCCESS` + 「准备就绪 · N 项功能」，主按钮「开始构建」带实心三角。
- 完成态（`4-done`）：格内画满 11 个勾，环为白色整圆 + 100%，命令栏状态点 `SUCCESS` + 「构建完成」，主按钮换刷新图标「重新构建」；日志体滚到底端，槽贴底 12（5px 圆角、`LINE` 加深），可见 7 行（`[步骤 6/11]` 到 `[步骤 11/11]` 加一行完成语）且末行必须收在「构建成功完成!」——11 步只走到 8 步的日志不能与 100% 同屏。
- 失败态（2027-01-01 裁定）：屏幕停在第 k 步不动，不跳完成页。错误显示分两层，**底栏给结论，日志卡给全文**：
  - 底栏状态区（`cmd-text`，`CMD_STATUS` 12.5/500）显示引擎最后一条错误的首行（`[FAILED]` 那一行去掉前缀后的正文），字色 `ERROR_TEXT` `#B42318`，状态点换 `ERROR` `#C0392B`，状态语「构建失败」；单行不折行，超出宽度以省略号收尾。这一行与 7.4 的 live 播报同源。
  - 日志卡整卡可竖向滚动（滚动条按 5.4：轨道透明、thumb `LINE_STRONG`、宽 ≤ 10），失败事件到达时自动滚到底端，让最后一行（含 `[FAILED]` 与其后续续行）可见；不新增弹层、不改日志卡高度、不新增字号档。失败后输入焦点给日志卡，上下键/滚轮可回看前面的行。
  - 完成区（钴蓝封面）不承担任何错误显示；不用半透明遮罩盖住进度环。

- 卡内距（帧为准，2027-01-01 18:17 取钟，本机钟）：两个部件各有各的数，不能并成一行。
  - 进度卡 `.build-card`：宽档 `padding:14px 15px 2px`（`a10` / `a11` / `c11–c20` 同为这一行）→ 上 14 / 横 15 / 下 2；窄档 `padding:10px 14px 4px`（`b04-building.html:187`）→ 上 10 / 横 14 / 下 4。
  - 步骤卡 `.card`：`padding:16px 22px 14px`（`templates/build-steps.html:21`，628 宽）→ 上 16 / 横 22 / 下 14。
  - 量法：卡内缘到第一个子元素的墨迹，三个数各有各的读法。横向内缘 462（`v15-a10-building` y=300 处 461 是那 1px 边框，462 起是填充白）；**横 15** 取第 1 格名字墨迹 x 477（y 235 那行；阈值 <235 扫 y 228–251 得 477，换 <245 / <250 仍 477，逐行给 482 / 477 / 478 / 478 / 479 / 479 / 479 / 479 / 478 / 478 / 477 / 478）→ 477 − 462 = 15。**上 14** 取环顶墨迹 y 89 − 内顶 75 = 14、**±1**（扫 x 466–560 逐行 <235，环最左墨迹在 x 511，环在 `.dial` 116×116 盒里居中、永不落在横向内距线上，所以环只能用于纵向；横向取名字）。**下 2** 取末列发丝线止于 391、卡内底 393（x=625 那列 392–393 仍是填充白）→ 2。旧的「墨迹起 (477, 114)」与「字底 345 / 白底 347」两句作废：477 是名字不是环，345 是副文案的字底，副文案已删。`v15-b04-building` 窄档：内缘 96、名字墨迹 x 110（y 305）→ 横 14；环顶 139 − 内顶 127 = 12 上（±1，CSS 10）；下 4 只有 CSS 依据，帧上末列发丝线落在 363、卡内底 362，读不出 4。
  - cell 右内距两档同为 **12 + 1px 边框**（不是 3）。
- 应用侧按档拆：`theme.rs:551–556` 六个常量现为宽 `22 / 16 / 14`、窄 `14 / 10 / 4`，`theme.rs:580` / `:588` / `:596` 的 `build_card_pad_x` / `_top` / `_bottom(bp)` 按档返回，`view.rs:3475` 的 `progress_card` 取这三个函数。宽档这三个数属于步骤卡，与帧上进度卡 `15 / 14 / 2` 不符，A 按本条的像素证据改成 `15 / 14 / 2`，设计侧 `tokens.rs` 的 `BUILD_CARD_PAD_*` 已是 `15 / 14 / 2`（窄 `14 / 10 / 4`）。旧的四边 `18` 与 cell 的 `3` 已被上表取代。
- **A 要抄的五个数（一次给全，别再拆开找）**：① 格高 **60**（窄 **40**）；② **无 `row-gap`**，行 pitch 就是格高；③ 格内 `gap` **2**（窄 **3**）；④ 名字 **12.5 / 600 / `line-height 1.3`**，`white-space:normal` 折行、不设 `overflow:hidden`、不出现省略号；⑤ 卡内距 **`14 15 2`**（窄 **`10 14 4`**）——这一项属进度卡 `.build-card`，与步骤卡的 `16 22 14` 不是同一个部件。设计侧同名常量：`BUILD_STEP_CELL_H`（60）/ `_NARROW`（40）、`BUILD_STEP_NAME_SIZE` / `BUILD_STEP_NAME_LINE_HEIGHT` / `BUILD_STEP_GAP`（2）/ `_NARROW`（3）/ `BUILD_CARD_PAD_*`。`BUILD_STEP_ROW_GAP*` 无壳事实，已从 `tokens.rs` 删；`7 / 5` 那对属样张，也不再占应用常量名。

### 6.5 辅助页

- 设置：`page-center` 居中，表单项纵向排列（`input` / 开关 / 下拉）。字段行内距 `14 16`，行高按 `min-height` 语义：说明在当语折成两行时，行与卡都随内容长高，不裁字、不压字号（en / ja / ko / ru 实测比 zh 高 18–19px）。输入框按弹性宽占满行内剩余宽度，`浏览…` 按钮右缘不许越出卡内缘（五语实测同为 1028，卡内缘 1024）。
- 测试：`test-summary`、`test-dur` 等宽数值 + 结果列表。
- 关于：`about-name` 27 serif + 版本 + 许可信息。
- 键的段名表示文案归属，不表示显示位置：`log.admin*` 四条里，`adminDeclined` / `adminUnavailable` 显在步骤 3 顶部警示条、`adminRequired` 显在步骤 3 摘要位、`adminResumeDetails` 显在日志首行，键不搬段（搬键要动 `app.rs` 四处调用 + 10 份 i18n + 5 个壳，换来的只是键名好看）。

## 7. AccessKit 角色表

v14 现状（对照用）：`aria-label` 22、`aria-hidden` 17、`aria-expanded` 6、`role="switch"` + `aria-checked` 5、`aria-pressed` 3、`aria-controls` 2、`aria-current` 1、`role="progressbar"` 1、`tree/treeitem/group` 若干；`aria-live` 与 `role="status"` 为 0。

写法约定：本节用 AccessKit 的语义名（`Role::TreeItem`、`toggled`、`expanded`、`selected`、`numeric_value`、`live`、`disabled`、`hidden`），绑到锁定版本的 gpui 无障碍 API；名字对不上按语义就近映射，语义不删减。

### 7.1 组件树（`Tree` / `TreeItem`）

- 结构：
  | 树根 | `Tree` | `$t('wizard.componentTree')`，children = 过滤后可见的顶层节点 | — |
  | 分类行（9） | `TreeItem` | 「分类名 + `n/m`」，例：`输入法 3/5` | `expanded` = 是否展开；展开时 children = 系统分组行（或直挂叶行） |
  | 系统分组行（5） | `TreeItem` | 「分组名 + `n/m`」 | `expanded`；children = 叶行 |
  | 叶行（87） | `TreeItem` | 组件名 | `toggled` = On / Off（二态）；锁定项 `disabled` |
- 详情栏当前展示的行 `selected = true`，同一时刻至多 1 个，其余 `selected = false`。
- 折叠箭头（v14 `.tree-twisty`）不单独建节点：展开 / 折叠走 `TreeItem.expanded` 与 `Expand` / `Collapse` 动作；点箭头与点整行的差别只属于指针交互。
- 层级靠嵌套 children 表达；组件库的 TreeItem 若要求 `level`，分类 1、分组 2、叶 3。
- 动态：搜索过滤、展开 / 折叠、勾选改变计数时，重建受影响子树（或整棵）；label 里的 `n/m` 同步改写。
- 键盘（焦点在树内）：
  | 键 | 行为 |
  | `Up` / `Down` | 上一个 / 下一个可见行；不回绕 |
  | `Right` | 收起 → 展开；已展开 → 焦点进第一个子项 |
  | `Left` | 展开 → 收起；已收起 → 焦点回父项 |
  | `Home` / `End` | 第一个 / 最后一个可见项 |
  | `Space` | 叶：切换 On / Off；分支：混 → 开 → 关 → 开 |
  | `Enter` | 在右侧详情栏打开该项详情（同 `Click`） |
- 辅助动作：`Click`（行主动作）、`Expand`、`Collapse`、`Focus`。

### 7.2 三态开关（`Switch`）

| 属性 | 取值 |
|-|-|
| 角色 | `Switch`（分支三态开关与叶开关同角色） |
| label | 分支名 / 组件名 |
| description | `已启用 n / 共 m`（仅分支） |
| toggled | `True` 全开 / `False` 全关 / `Mixed` 部分开（原 `aria-checked` 混态） |
| disabled | 锁定分支 / 锁定叶 |
| 主动作 | 切换：关 → 全开；全开 → 全关；混 → 全开 |

- 键盘：`Space` / `Enter` 触发切换；焦点环与树行共用（5.6）。
- 三态不只靠颜色：混态另有横线滑块（5.3），`toggled = Mixed` 独立表达。
- 切换后立即更新 `toggled` 与 description 的计数，同时刷新祖先分支的 `toggled`。

### 7.3 进度环（`ProgressIndicator`）

| 属性 | 取值 |
|-|-|
| 角色 | `ProgressIndicator` |
| label | 阶段名或固定「构建进度」（取 i18n 键），**不含数字** |
| numeric_value | 0–100；未开始 0，按阶段推进，完成 100 |
| min / max | 0 / 100 |
| 更新 | 每次值变化发一次属性更新；同帧多次变化合并为一次 |

- 读值只出一次：环心 `.progress-dial` 数字是同一数值的可见文本，节点 `hidden`，由 `numeric_value` 播报百分比。
- 环：轨道 `LINE_SOFT`、弧 `ACCENT`、弧长变化 `PROGRESS_ARC_MS` 线性；环本身不旋转。
- 状态点 `status-dot` 与 `pulse`、`spin` 都是装饰，`hidden`；状态语义由 7.4 的 live 文本承担。

### 7.4 状态播报（新增 `Status` + `live`）

v14 没有 live 区，GPUI 版补两个节点：

| 节点 | 角色 / 属性 | 内容 |
|-|-|-|
| 状态栏文本 `cmd-text` | `Status` + `live = Polite` | 当前状态文案，与可见文本同源 |
| 错误提示条 `notice-error`（含 `notice-text`） | `Alert` + `live = Assertive` | 错误文案；条出现即播报，消失不播报；图标 `hidden` |

写入 live 的时机（文案每次变化写一次，文本相同不重写）：

1. 安装源挂载完成 / 失败；
2. 开始构建；
3. 构建每个阶段切换：`第 k 步，共 8 步：<阶段名>`（k 从 1 起）；
4. 构建完成（带输出位置）；
5. 构建失败（带失败阶段名）；
6. 取消构建；
7. 更换安装源、切换方案导致状态栏文案变化。

规则：

- 同一时刻只有一条 status 文本；新消息替换旧消息，不排队。
- live 文本不带装饰符号、emoji、省略号动画。
- `spin`、`pulse`、进度数值变化、日志逐行追加（日志区用普通滚动文本，不设 live）都不写 live。
- `Assertive` 只用于 `notice-error`；警告类（若接入 2.3 的 warning 令牌）用 `Polite`。

### 7.5 其余控件

| 控件 | v14 | AccessKit | 备注 |
|-|-|-|-|
| 步骤导航项（4） | `button` + `aria-current="step"` + `disabled` | `Button`；当前步 `selected = true`；不可达 `disabled`；label = 步骤名 + 提示 | 不再用 `aria-current` |
| 辅助入口（设置、关于） | `button` + `.active` | `Button`；当前辅助页 `selected = true` | |
| 语言胶囊 | `select` + `aria-label` | `Button` + `expanded` + `has_popup`；弹层 `ListBox` + `Option`（或 `Menu` + `MenuItem`），当前语言 `selected = true` | 状态与键位见 5.2 |
| 窗口控制（3 键） | `button` + `title` + `aria-label` | `Button` + 原生命中区 Minimize / Maximize / Close；label 与 title 同源；最大化键在「最大化 / 还原」间切换 | 顺序见 7.6 |
| 方案行（预设单选） | button + 单选记号 | 同组 `RadioButton`（或 `Button` + `selected`），仅当前项 `selected = true` | 组语义 `RadioGroup` |
| 搜索框、路径 / 输出目录输入 | `input` + `aria-label` | `TextInput`；label 取字段名，description 取提示 | IME 规则见 §9 |
| 展开全部 / 折叠全部 | `button` + `aria-label` | `Button`，label = `wizard.expandAll` / `wizard.collapseAll` | |
| 图标、章节号、folio、分隔线、状态点、进度数字 | `aria-hidden` | 不建节点或 `hidden` | `CHAPTER_INK` 1.74:1 不得承载信息 |

### 7.6 通用规则

- 每个可交互节点都有 label，不拿 placeholder 当标签。
- 禁用用 `disabled`，不用 `opacity` 假禁用。
- Tab 顺序与 v14 DOM 顺序一致：语言胶囊 → 窗口控制 3 键 → 左轨 4 步 → 页脚 2 入口 → 主区 → 命令栏。
- 焦点可见：5.6 的 2px `ACCENT` 外环 + 2px offset，不被 `overflow` 裁切。
- 键盘可达：不碰鼠标能走通 4 步向导、组件树（展开、勾选、看详情）、语言下拉、日志复制 / 清空、窗口三键。

## 8. 对 v14 的修订（GPUI 版生效）

第 20–37 条是已经裁定的定稿，不再进待裁表；要改得重新裁定。待裁表现在为空（唯一挂着的是「模板 ③ 段 guard 口径」，都写在 §10 与第 35 条里，属于待定决策而不是待裁条目）。

| # | 位置 | v14 | GPUI 版规则 |
|-|-|-|-|
| 1 | 左轨当前步骤 `.nav-step.current` | 实底 `ACCENT` + 蓝色柔影 + 右侧 chevron，宽出血至右缘 | 改浅底：底 `ACCENT_SOFT`，文字与序号 `ACCENT`（对比 6.14），左侧 3px 实底 `ACCENT` 竖条（`NAV_CURRENT_BAR`），左圆角 14（Narrow 12），右侧出血 +8（Narrow +6）通到轨发丝线，去柔影、去 chevron；`.nav-step-hint` 隐藏。**序号是裸宋体数字，不是序号圈**：34px 方盒（`NAV_STEP_NO_BOX`）、无边框、无底色、无圆角，`NAV_STEP_NO` 25 / 600 / 行高 1，静默步 `TEXT_MUTED`、当前步 700 且 `ACCENT`，完成步换 16px `check` 图标（`SUCCESS_TEXT`）。v14 图标轨已把 `.nav-step-index` 覆盖成 `border:0;border-radius:0;background:transparent`，252px 轨上的 30px 圆角小方块在图标轨不存在。**选中方案行保留实底钴蓝** |
| 2 | 构建步骤 | v14 的 8 步是设计稿虚构（加载配置 / 挂载 WIM / 应用补丁 / 配置系统 / 添加驱动 / 优化映像 / 生成 ISO / 完成），与引擎不符；副文案单一「正在…」，待执行与已完成步骤也显示它 | 按引擎真值改 **11 步**，序号、名字、顺序、权重全部对齐 `BUILD_STEPS`；每步三态 `pending` / `active` / `done`，五语全文见 `gpui/assets/build-steps-three-state.json`（由 `gpui/build_steps.py` 生成）；完成态不得出现「正在…」，待执行不得出现进度语；不再有虚设的「完成」步，完成态由 `BuildComplete` 把 11 格全部置 done |
| 3 | 方案事实列 `.plan-meta` | 宽 122px 的 footer 列里放 116px 文本框，英文 `71 items · ~+1491 MB` 折行 | 事实列定宽 142、右对齐、12 / 600、单行不折（决定 43.1）；142 内最宽的 ru 133.8px（`71 эл. · около 1491 МБ`）落一行；窄档 112（窄档无壳，本轮未动）；那个 116 px 上限随 `PLAN_META_MAX_W` 退役，留着只会裁掉 133.8 这条；另删掉五语 `planMeta` 里多余的加号（原文读成「约 +462」，见第 19 条） |
| 4 | 章节数字 | `-webkit-text-stroke` 2px / 1.5px | 首选实心 `CHAPTER_INK`（5.1）；字形描边 / 仿描边只在附录备选，未采用前不排期；仍 `hidden` |
| 5 | 交付截图 `1-empty.png` | 关闭按钮带 hover 红块 | 重拍时指针移出标题栏 |
| 6 | i18n | `toolbar.utilities` 4 语种有、en 无、全库零引用；zh-CN 的 `components.media_player.desc`、`components.mat_office2007.desc` 与英文同值 | 删 `toolbar.utilities`；补两条中文描述 |
| 7 | 状态播报 | `aria-live` / `role="status"` 为 0 | 状态栏加 polite live；错误条 assertive；构建开始、每次阶段切换、完成、失败各写一次 |
| 8 | 警告令牌 | 4 个 `--warning*` / `--accent-tint` 零引用 | 按 2.3 接入或删 |
| 9 | 构建日志的 emoji 与语言 | 引擎输出 `✅ {} completed`、`❌ {} failed: {}`、`✅ Build completed successfully!`，与中文日志混排；五语下日志都是中文 | 引擎去掉 emoji，改 `[OK]` / `[FAILED]` 前缀；日志正文不翻译；等宽栈必须带 CJK 回退，`ko` 为 KR → SC（3.5） |
| 10 | 补丁文案来源 | 组件名 / 描述已走 i18n；引擎 TOML 的 `name` / `description` 为中文单语 | 界面只读 i18n 的 `components.<id>.name` / `desc`，不渲染 TOML 文本（3.5） |
| 11 | 底部命令栏 | 横跨整窗（`margin: 0 16px 14px`），压在左轨上：轨的 `border-right` 被截断，页脚白卡与命令栏白底叠成 8–10px 窄缝 | 命令栏只浮在工作区，左缘 = 轨宽 + 16；左轨通高、竖线不断；页脚入口底边与命令栏底边同一基线（4.5） |
| 12 | 图标与文字符号 | 分类、方案、语言胶囊、窗口三键、左轨入口都用 `▤ ⚒ ▦ ▥ ▣ ✂ ◎ ▾ ❐ ✕ ⚙ ⓘ ♪ □` 这些字符冒充图标；随包子集里没有这些字形，文字字形还带子像素彩边 | 一律改 `assets/icons.json` 的 46 条路径，数据表存图标名、视图查表绘制，路径按当前字号缩放（3.6）；映射表见 3.6 |
| 13 | 启动语言 | 固定按上次选择，首次为 `en` | 默认跟随系统界面语言，`config.json` 的 `locale` 为空即跟随；下拉首项「跟随系统」可切回（4.6、5.2） |
| 14 | 语言胶囊宽度 | 宽度随当前语言名变化（`flex: none` 自适应） | 保持自适应，不设固定宽；五语上限 107px（简体中文），标题栏右侧三键在 800 宽下不重叠（5.2） |
| 15 | 标题折行 | `text-wrap: balance` 自动折行，ja 把「機能セットを選択」断成「機能セッ / ト」 | 标题类键可带 `\n`，只放词组边界；渲染层按 `\n` 分行、不二次折行，关掉 `balance`；ja 写 `機能セットを\n選択`（3.3） |
| 16 | 窄窗页头字号 | 窄窗没有单独的页头档，按 40 排出后挤成两行 | `PAGE_TITLE` 的 Narrow 档取 26（`narrow-800.png` 页头墨高 24 ≈ 26 × 0.92），长页短页共用（3.3） |
| 17 | 组件详情条目 | `该组件的作用` 三条为 v14 写死中文，i18n 无键 | 五语帧（C06–C10）只画键支撑内容，条目区等 `components.*.features[]` 补齐再画；A07 保持原样（6.2） |
| 18 | 设置页字段行 | 行高固定，长语言说明折行会顶出卡外 | 行进 `min-height` 语义：说明折行时卡随内容长高，不裁字、不压字号；实测 en / ja / ko / ru 比 zh 高 18–19px（§6.5） |
| 19 | 方案事实列文案 | 五语 `planMeta` 都多一个加号：`~+{size}` / `约 +{size}`，屏上读成「约 +462 MB」 | 删加号：en `~{size}`、zh-CN `约 {size}`、ja `約 {size}`、ko `약 {size}`、ru `около {size}`（俄语不用 `~`，小字里易被当连字符）。两棵 `assets/i18n` 树同改，C01–C05 按新文案重出；宽度见 `i18n-lengths.md` 的方案事实列一节 |
| 20 | 详情栏条目的来源 | 照 v14 写死的中文抄进五语，等于把示例当事实 | 条目只从 `components.json` 里组件自带的 `source_desc` / `features_zh` 派生（只有中文，87 × 3 = 261 条）；缺五语就记缺口、不画，补键排在 C 组之后（6.2 / 17） |
| 21 | 正文孤行 | ja `planDesc` 折 4 行、末行只剩「す。」 | 不给正文开 `\n`（正文是会改的翻译，`\n` 会把排版焊进文案）；不加 `line-break: strict`（它管禁则不管孤行）；孤行归翻译层改文案长度（3.3） |
| 22 | 样张与规则的左轨字距 | A/B 组 19 张 zh 帧用 0.18em，C 组按 §3.3 用 0.04em，同一档出现 4px 差 | **按文种判，不是全语一刀**：CJK（zh / ja / ko）0.04em、拉丁（en / ru）0.18em。A/B 组 19 张 zh 帧按 0.04em 重出（墨宽 47 → 41，窄窗 42 → 37）；C 组拉丁帧保持 0.18em（墨宽 en 59 / ru 50 / ja 50 / ko 46 / zh 41，按基线 §1 第 6 条口径量），C11 en 与 C15 ru 曾误落 0.04em（49 / 42），本轮已改回（3.3） |
| 23 | 构建阶段文案走拼接 | 渲染层用 `stepOf` + `buildDescRunning` 拼，zh 拼出「第 3 步，共 11 步 · 正在构建，请保持 BanaPE 打开」，比设计稿长且语气不同 | 新增 `wizard.buildPhase`（五语，`{current}` / `{total}` 占位）；A10 的写法不动，C11–C15 改用该键（6.4） |
| 24 | 键数口径 | 文档曾把一个过时的叶数（按「376 + 22」的算法）当定值写，且称由 `i18n::KEY_COUNT` 断言；该常量已随根 `src\` 在 `204dbc1` 删除；另一处又把两棵树混成一个数、写成「五语各 401 / 402」 | 一律写 **flat 口径**（`scripts/gate.py` 的 `flat_keys`，数组元素按 `key[i]` 逐条计）：**现为 411 叶，五语同数**（§10 有逐语字节与指纹）；沿革 398 → 404 → 405 → 411，逐次变更见本节第 43 / 46 条与台账第 135 条，不在此另列中间数；不再引用 `KEY_COUNT`（10） |
| 27 | 折行不登记等于回归 | 详情标题 en / ru 折两行、ja 正文孤行，文档只写「允许两行」，后来人看到两行会当回归查一晚上 | 折行按「语种 + 键 + 行数」登记进 `screenshot-baseline.md` §7.4；没登记的两行即判回归（3.3） |
| 28 | 单语改文案 | 应用侧单独把 zh 的 `wizard.sourceMissingBoth` 改成「没有 install.wim 和 sources\boot.wim」（并列否定，可读成「没有 A，并且 B 在」），en / ja / ko / ru 仍是「既没有…也没有…」，五语不再对称 | 五语是一组键值：改一条就是五条。定稿先出稿、五语同时落、重算 sha 与字节；单语动手按「五语不对称」当缺陷追。zh 已回「这个文件夹里既没有 install.wim，也没有 sources\boot.wim，换一个试试。」（与 en `Neither…nor…` 同构） |
| 25 | 窄窗日志行数 | 窄窗沿用宽档 20px 行高后，96 高的体内出现半行残字 | 不新开窄窗字号档（行高两边都是 20），只按档给行距：宽窗 pitch 20、窄窗 pitch 21（`padding 10 12` + `gap 1`）。两条规则记在 6.4：日志体只显示整数行、裁切必须落在行边界；体高 = 上下内距 + 整数 × pitch。B04 体内嵌块实测 **416–509**（高 94）、四行墨 430–439 / 451–460 / 472–481 / 493–502、末行墨底到体底净空 7px（6.4） |
| 26 | 方案卡固定高度 | `.plan` 写 `height:124px`，长语言方案名顶出卡外 | 改 `min-height:124px`；zh 卡也随之从 122 长到 124，A05 与 C02 现在同坐标（126–523，`screenshot-baseline.md` §5） |
| 29 | 源选择文案与实现 | 设计源要求「先在资源管理器里双击挂载 ISO」再选文件夹，主按钮叫「选择文件夹…」 | 以实现在准（`app/src/iso.rs` 已做直选与挂载，手动挂载这一步在代码里不存在）：设计源跟进、不回退。五语 `wizard.emptySourceDesc` 改成「选 ISO 文件或 install.wim 所在的文件夹，ISO 由 BanaPE 挂载，挂载时请求一次管理员确认」（按次口径的定稿见第 35 条），`wizard.pickSourceBtn` 保持「选择源…」；空态列宽 262 不动，行数按实测走（6.1） |
| 30 | 承诺即规则 | 文案容易写成「关闭 BanaPE 就卸载干净」 | 界面写出来的时机必须真的被代码覆盖：卸载只覆盖换源（`app.rs:1052`）与关窗（`app.rs:1404`），崩溃 / 任务管理器结束 / 构建中拔盘不覆盖；且卸载静默失败会把映像留着、界面无键承接。文案不写「总会卸载」「关窗就卸载干净」，也不承诺卸载失败会提示（6.1） |
| 31 | 模板里的文案字面量 | 出图模板与脚本写死 `选择文件夹...`（三个句点），i18n 值是 `选择文件夹…` | 模板与出图脚本不许出现文案字面量，一律取 i18n 值（占位符渲染）：`@@EMPTY_DESC@@` / `@@PICK_BTN@@` 由渲染时从 `zh-CN.json` 填。这不是错字，是图不读 i18n——文案改了图不会变，门禁也查不出。判据已成 gate 的 `copy guard`（`scripts/gate.py` 2.1）：设计源里 `.py` / `.html` / `.svg` / `.j2` / `.tmpl` 出现两条以上 CJK 或西里尔字母连排即红，白名单只有字体族名与语言标签 |
| 32 | 步骤表自带五语文案 | `gpui/build_steps.py` 把 11 步 × 5 语的名称与三态句子写在自己身上（258 处、55 行），`copy guard` 因此红 | 文案搬进 `gpui/assets/build-steps-source.json`（`assets/` 在 guard 的跳过目录里），脚本只读不算；输出不变（三态表 12,320 B、`steps[]` 逐项相等），并由 `assert` 兜住权重合计 100 与每条四句的长度 |
| 33 | 详情栏三条作用暂不补键 | 261 条 `features_zh` 只有中文，i18n 里没有对应键；两条路线（`components.json` 加五语 / `components.<id>.features[0..2]`）都撞在「四语译本不存在」上 | **暂不补**：落键只能是四语留空（门禁查空值即红）或四语抄中文（假翻译）。缺口保持已量化的未解项（87 × 3 = 261 条是实测；补全走 i18n 时的 1,305 叶与键表 411 → 1,716 都是**推算**——87 × 3 × 5 + 411，盘上无译本可数）；翻译到位后一次性落 1,305 叶、走 i18n 路线，不给 `components.json` 开第二条文案轨（6.2） |
| 34 | 标题的 `\n` 在树页被折成空格 | 树页 h1 用的是 `機能セットを\n選択`，HTML 把换行折成空格，标题里出现一处假间隙（C08 宽 468 → 458） | 树页 h1 在每种语言都保持单行：下方的分栏面板位置固定，标题行数一变就按语言错位。出图时把标题里的换行 join 掉再填（`gen_c_more.py` 的 `tree()`），不留空格；其余页面按 §3.3 照 `\n` 分行（plans 页的 ja `機能セットを / 選択` 就是照分行出的） |
| 35 | 「首次」写成了一次性承诺 | 第 29 条落的文案是「首次会请求管理员确认」，但改动前 `unmount` 也走提权，换源与关窗各会再弹一次 UAC，其中一次发生在用户点 X 关窗时 | 裁：关窗与换源不许提权（实现已改 `Elevation::Silent`，两个调用点 `app.rs:1052` / `app.rs:1404`，单测 `the_silent_detach_never_asks_for_elevation` 钉住「脚本里没有提权动词」）。文案跟着改成按次口径：`ISO 由 BanaPE 挂载，挂载时会请求一次管理员确认。`（en `BanaPE mounts the ISO itself; mounting asks for administrator approval once.`），五语同构、不省「一次」，也不写「首次」。卸载静默、失败留挂载且界面不提示，所以文案一个字也不提卸载；卸载失败要不要补提示键，等实现给出可展示的位再定 |
| 36 | 值里的 `\n` 落进 HTML | 树页 h1 的值带显式换行，直接塞进标签后 HTML 把换行折成空格，标题中间出现假间隙（C08 墨宽 468 → 458）。看图才看得见，读代码看不出来 | 立规：**文案值里的 `\n` 不许以任何形式落进 HTML**。渲染器按部件显式决定，只有「分行」与「无空白连接（换行连同前后空白一起吃掉）」两种，没有「交给浏览器折」。判断归部件不归文案：plans 页无固定分栏 → 分行；树页 h1 下方是固定 y 的分栏 → join（3.3、第 34 条）。已落在 `render.py`：壳上写 `@@key?br@@` / `@@key?join@@`，值带 `\n` 却漏指令或是单行值却写了指令，都非零退出；`c03-plans-ja.html` 的 plans h1 用 `?br`，改后 45 / 45 diff 0 |
| 37 | 换源时旧 ISO 仍挂载 | `unmount` 的 `Silent` 失败（`StillMounted`）会被换源路径丢弃，换完源用户看到的是「新映像已挂载」，旧映像其实还占着盘符；关窗路径没有窗口可提示，但换源路径有警示位 | 换源路径收下 `Err(StillMounted)` 并在步骤 1 的警示条给一条提示：新键 `wizard.sourceDetachPending`（五语、两树同值），语义是「上一个 ISO 仍处于挂载状态，可在资源管理器里断开」，不阻塞换源、不弹 UAC、不重试提权；关窗路径保持静默（`let _ =`），写进 6.1 覆盖表的「不覆盖」列。配色按 2.3 实测：只有「错误条」一种形态（`ERROR_BG` / `ERROR_BORDER` / `ERROR_TEXT`），`WARNING*` 三个零引用常量走删除那一支 |
| 38 | 截图里的引擎日志被当成 UI 文案 | 45 个壳里 91 行日志是逐字写死的，`copy guard` 把它们算成「模板自己写文案」；补键等于给引擎吐的句子造五语翻译（造事实），加豁免标记等于给 guard 开一个谁都能圈地的洞 | 立规：**截图里的日志是 fixture，不是 UI 文案**。日志行整体搬进 `gpui/assets/engine-log.json`（单语、引擎原文、不翻译），壳上写 `@@engineLog.<id>@@`；`id` 是整行文本 sha1 的前 8 位，所以同一句跨帧是同一个键（首轮按帧+行序切出 91 个，复用后 73 个），`frames` 另记每帧的键序。命名空间用 `engineLog` 不用 `log`：i18n 已有 `log` 组（`log.step` 等）。guard 零豁免，`assets/` 本就在跳过目录里（同第 32 条先例） |
| 39 | 语言名进了 i18n | 切换胶囊的静态标签 `简体中文` 24 处 + `日本語` / `한국어` / `Русский` 各 5 处，若做成 i18n 键就是五份完全相同的副本（`简体中文` 在英文界面里也叫 `简体中文`） | 立规：**语言自称不随界面语言变，故不进文案表**。新建 `gpui/assets/languages.json`，按 locale 码给自名（含 `en: English`），壳上写 `@@language.autonym@@`，`render.py` 按该帧 locale 取；应用侧同一组五个自称来自 `app/src/i18n.rs:29–37` 的 Rust 静态表，同一道理。键数不动（411 叶），指纹不动 |
| 40 | 组件作用三条仍写死在壳里 | 第 33 条裁「`features_zh` 暂不补键」，但 A06 / A07 / B02 的条目区把三条整句写进了壳：`添加完整目录结构文件`、`微软拼音/五笔/郑码等`，`copy guard` 照红；同时叶行的名字位被填了 `desc`（`SysWOW64 基础` 的位置显示 `WoW64 32位兼容层基础支持`） | 条目区改读 `gpui/assets/components.json` 的 `features_zh`：壳上写 `@@components.<id>.feature.<n>@@`，`render.py` 从该 fixture 取（`features_zh` 只有中文、没有译本，按第 33 条不进 i18n，键数仍 411）。叶行名字位回到 `components.<id>.name`、副行回到 `components.<id>.desc`（名字与描述**是**有译文的，留在 i18n，不进 fixture：第 33 条的裁决只覆盖没有译本的 `features_zh`）。A06 / A07 / B02 三帧按实测重出 |
| 41 | 送达帧上出现设计标注 | `v15-build-steps.png` 底部有一条图例 `待执行 · 1px 发丝圆 + 序号` / `进行中 · spinner` / `完成 · check` / `失败 · x`，是写给读设计的人的解释，BanaPE 永远不会显示 | 判据一条：**帧里出现的每句话，界面都得说得出**。图例整块从壳里撤掉（含 `.legend` 两条 CSS），说明文字进本节与 §6.4；三态仍由 11 格本身呈现。实测差异只在那行标注：旧帧图例墨迹 y 478–495、虚线框 44–90，撤后 diff bbox (24,463)–(652,513)，其余像素未动，帧仍 672×520。要图例另出一张 `spec-legend` 帧，不进 45/45 基线、不用 `v15-*` 命名 |
| 42 | 占位符把相邻文案咬进参数 | 早一轮把 `源：` / `产物已保存到 ` / `第 3 / 11 步` 这类句子切成「字面量 + 键」的碎片，参数又写成命名式，`render.py` 改成位置参数后，交付帧上真的印出了 `源：path=E:\sources`、`产物已保存到 path=E:\out`、`ステップ current=3 / total=11` | 立规：**整句能取整键就取整键，切碎是最后手段**；参数位置式 `@@key|3|11@@`，个数必须等于值里的洞数（多一个少一个都非零退出），参数只许字面量、不许嵌套键引用；值被切成碎片时，回填后必须与原文逐字相同才落。同时给 `render.py` 文件头写明两条：占位符匹配非贪婪（贪心会吞掉下一个 `@@`），路径类的值不许把后面的占位符咬进洞里。按此改正后 11 张帧重出（4 张日志帧、7 张 note 帧），`--check` 复归 45 / 45 |
| 43 | 键数出现两个口径 | 文档长期并存「设计树与随包树两个叶数」与「app 独有 4 键 20 条」，每加一个键都要两边对账，谁是上游反复出错 | 2027-01-01 19:00 实测五语同数：**411 叶**，字节 en 20,670 / zh 20,672 / ja 24,973 / ko 22,677 / ru 29,006，sha256 前 12 见 §10，两份 i18n 逐字节相同。**全文档只写这一个数 411**；沿革 398 → 404 → 405 → 411，逐次变更见本节第 24 / 46 条与台账第 135 条。裁定：**发货 i18n 为唯一真源，设计副本只许跟着改、不许反向同步**；「两树同值比对」这道工序取消。加键按行插入保持原排版，不整份 reindent —— 无意义的 diff 让人看不出真改了什么 |
| 44 | 窄档列数建在一个算错的数上 | 本文件写过「816 宽下左轨约 200、内容区约 510、四列每格约 110、名字被截成 `Prepare…`」，三列的决定建在这个 110 上；它按 440 卡宽算，而窄窗卡片实测 685 | 那段推理已删（§6.4 同处已改）。帧侧两档名字位**必须分开写**：窄档 150.75（卡 685 → 内宽 655 → pitch 163.75 − 右内距 12 − 1px 格线）、宽档 136（定义与数值见 §6.4，此处不再重述；起笔 477 / 626 / 777 只作 sanity，不进定值）。17:43 那版只写了 150.75 并把它当全档位数，据此判「换行不会有变化」，实测 4 张宽档帧各变 637–1502 px、名字掉两行——该判据由本条作废。现结论：**两档都折行、都不截断；格高保留 60（窄 40）**（台账 144 第三条由秘书撤回：两行 32.5 + 标记 14 + gap 2 = 48.5 < 60，改 auto 会改卡高、吃掉两卡间距。此处原写 33.8 / 49.8，即 2 × 16.9 与再加 16 的结果，与 §6.4 那句 16.9 同源错数；实际行高 12.5 × 1.3 = 16.25）；格内无副文案之后宽档也有空间。应用侧「每格约 96px」「截了 8 个」两条早撤；`view.rs` 宽档 `text_ellipsis()` 一支及其注释（拿 139 对 150.75 当判据）由 A 删。B04 定版四列，`BUILD_STEPS_COLS_NARROW` 已删、`build_step_cols()` 直接返回 `BUILD_STEPS_COLS` |
| 45 | 「四列放得下」全靠算 | 宽度表用替代字体度量（Segoe UI / 微软雅黑）顶替 GPUI shaping，而余量只有 6px，几 px 误差就能翻结论 | 判据换成**出图实测**：45 张全量重出、逐像素对比。2027-01-01 18:17 取钟，本机钟 这一轮分两步：先撤格高重出（15 变 / 30 不变：`a09` / `a10` / `a11` / `b04` / `build-steps` / `c11–c20`），再按台账 144 第三条把格高恢复重出（相对上一版 14 变 / 31 不变），样张 `.cell` 对齐再 1 变（`v15-build-steps` 46,968 px，bbox (15,182)–(661,424)），末态 `render.py --check` 45 帧 / 0 problem。宽档真折行的只有 ru 第 2 格（`Копирование` / `boot.wim`，墨带 236–247 / 251–260）与 ja 第 3 格（235–245 / 251–261），zh 一格都没折。省略号自此全档不出现；`i18n-lengths.md` 的逐语墨宽仍作参考：zh 83 / en 122 / ja 139 / ko 118 / ru 132。第三步：台账 148 撤回 `row-gap 14`（前提「格高已撤」是假的）后又重出一次——14 变 / 31 不变（`a09` / `a10` / `a11` / `b04` / `c11–c20`），`--check` 45 帧 / 0 problem，末态为**格高 60（窄 40）+ 无 `row-gap` + `gap 2`（窄 3）** |
| 46 | 帧上还剩三处真文案 | `a03-source.html` 的 `已检测到：` + 等宽文件名 + 括号尾；`c05-plans-ru.html` 与 `c10-tree-ru.html` 的 `· 30 / 31 компонентов` 是壳自己写的句子（其余四语早已走键，俄语与英语是漏网的） | 两处都落成占位符：`a03` 整行走已有的 `pages.source.detected`（`{filename}` / `{version}` / `{size}` 三个位置参数），代价是文件名不再等宽——实测像素差 1,851 px、bbox (605,290)–(866,303)，只在那一行，其余未动；`компонентов` 那两句是**同一句在同一位置**，按第 47 条用同一个带参数的键 `wizard.planComponents` = `{0} 个组件` / `{0} components` / `{0} コンポーネント` / `{0}개 구성 요소` / `{0} компонентов`，十个状态行（plans 与 tree 各五语）全部改用它，壳里不再有数字字面量。键数为 **411 叶**，五语同数（两份 i18n 同步、字节相同；逐语数与指纹见 §10，沿革见本节第 43 条）。`copy guard` 实测由 3 处降到 **0 处 / 0 行** |
| 47 | 同一句跨帧写成两个键 | 俄语那两句若按帧切键，`30 компонентов` 与 `31 компонентов` 就成了两个键、两份译文，下次改文案必漏一处 | 立规：**同一句跨帧必须是同一个键**，数字差异走位置参数。遗留：俄语属格随数变（31 应写 `31 компонент`），一个模板给不了两种形式，渲染器也不做复数规则；2027-01-01 16:07 裁定采**标签形**，16:20 定为**小写冒号形**：ru `wizard.planComponents` 的值是 `компонентов: {0}`（复数是语言的事，渲染器不搬语法；`·` 后的段标签不大写，大写会被读成标题），其余四语的屏上字不动。带该键的壳 14 个，其中 ru 帧两张：`c05-plans-ru` 重出 diff 665、bbox (311,690)–(412,699)，`c10-tree-ru` diff 646、bbox (218,690)–(316,699)，都只动状态行；`c15-build-ru` / `c20-build-done-ru` / `c25-settings-ru` 不用该键，diff 0 属正当 |
| 48 | 断点表外又多一层宽度判定 | `view.rs` 曾在 `bp != Narrow` 上再叠 `&& width >= 1000.` 的行内判定，Compact 的 921–999 因此把居中 folio 藏了，而 §4.2 的三档表里没有这一档 | **判删**（2027-01-01）：回到 `bp != Breakpoint::Narrow`，`spread_folio_visible` 保留函数名、函数体只判档位，`SPREAD_FOLIO_MIN_W` 与钉 1000 的那条断言一并删；应用侧同一裁定已派（A 执行），本条只记设计侧判据与证据。证据（整帧 921×740，页面本身钉到 921 宽，不是把 1120 画布按 921 视口截——那样右侧簇被裁在 920，报出来的是假碰撞）：品牌簇右缘 299、folio 墨迹 404–516（宽 113）、语言胶囊左缘 672，左右余 104 / 155 px；同一方法在 1000 / 1040 宽复测余 143 / 194 与 163 / 214 px（folio 今天只在 ≥1000 画，921 是删阈值后才出现的情形）。原文 `A:\tmp\stage5\evidence\folio-921\*-full921.png`；量法：每列在 0–47 行取最小亮度、`<205` 记墨迹、间隔 ≤ 4 px 合并。判据不变：断点只三档，样式要按宽度走必须先成 `Breakpoint` 变体 + `BREAKPOINT_*` 常量。前提：`app.name` / `app.subtitle` 四语都不翻译、品牌簇右缘恒 299，这 104 px 只有品牌簇变长才吃得掉；这两串若被翻译或变长，重测上面三样，要挡就进 §4.2 表并配 `Breakpoint` 变体，不许再开行内阈值 |


## 9. 验收

- 截图基准：`../assets/v14/*.png` 15 张，1120×740（`narrow-800.png` 为 800×600）；逐张对照见 `gpui/screenshot-baseline.md`（51 条：A 功能 14 / B 窄窗 5 / C 五语 25 / D 缩放 4 / R 参考 3），判定口径与允许差也在该文件。允许的差异仅限第 8 节第 1 条（左轨当前步浅底）、第 4 条（章节号实心代替描边）、第 11 条（命令栏左缘右移到轨宽 + 16，左轨竖线通到底）与 `1-empty.png` 重拍。
- 文本级（T）：字体族、字号、字重（折叠后）、行数必须一致；断行点须落在同一词组边界，允许 ±1 汉字位移；单字宽允许 ≤ 1px、整行 ≤ 2%（本项目自定义）。
- 章节号：字号按 §3.3 规则值判（1120 档 `SPREAD_CHAPTER_NO` = 185），渲染墨迹与规则值的偏差容许 ±8px；不与 v14 墨迹比位置（v14 是描边空心，字面高度不可直接比）。
- 空态拖放卡：底 `SURFACE_DROP`（`#fcfbf8`），其余卡 `SURFACE`（`#ffffff`）；两值不同是还原 v14，不是状态色。
- 窄窗空态卡宽：`assets/v14/narrow-800.png` 拍的是步骤 2（选中行钴蓝实底、无空态卡），空态窄窗卡宽无参考值，记 SKIP 并写明原因；SKIP 不计入通过。
- 五语：en / zh-CN / ja / ko / ru 各一张步骤 2 截图；标题栏不重叠（语言胶囊按当语内容取宽，上限 107px，不压窗口三键），`.plan-meta` 单行不折（文本盒 139 / 窄窗 127）。
- 启动语言（4.6）：删掉 `config.json` 后在 `ja-JP` 系统语言的机器上首启显示「日本語」；选「简体中文」重启后仍是中文；再选「跟随系统」重启回到「日本語」；首帧不出现英文再切换的闪烁。
- 字体：在未安装 Noto 的干净 Windows 上运行，标题仍为宋体。
- 字体覆盖：`ko` 下跑一次构建，日志区的中文引擎输出不出现方框（KR → SC 回退生效）；日志与补丁文本里不出现 U+2705 / U+274C 与方框。
- 对比度：第 2.4 节数值不变。
- 真窗口：拖动（仅品牌与 folio 区）、双击最大化 / 还原、最小化、关闭、贴边、Snap Layouts、125% / 150% DPI 下 46px 按钮与 32px 胶囊间距 10px 保持。
- 键盘：全流程不碰鼠标可走通 4 步；语言下拉、树、主按钮、窗口按钮焦点环可见。
- IME：搜索框中文输入，组合期不触发过滤，上屏后触发一次。


## 10. 交付物

- `gpui/SPEC.md`：本文件。
- `gpui/tokens.rs`、`gpui/tokens.json`：令牌数据。
- `gpui/assets/icons.json`：46 个图标的路径数据（24 网格、1.6 描边、round cap/join），从 `AppIcon.vue` 原样导出。
- `gpui/assets/i18n/{en,zh-CN,ja,ko,ru}.json`：5 语键表，**各 411 个字符串叶子**，五语同数；口径写死为 `scripts/gate.py` 的 `flat_keys`（数组元素按 `key[index]` 逐条计，不是把数组当一个叶子），下列每个数都按这个口径、并带取钟；设计副本 `gpui\assets\i18n` 与发货副本 `BanaPE-gpui\app\assets\i18n` 逐字节相同（sha256 前 12 相同，§8 第 43 条）。2027-01-01 17:27 发货侧删 `log.adminResumed`（1 叶），键数 **412 → 411**（`flat_keys` 口径；HEAD `64da165` 为 404，其间新增 8 叶，见台账 135 条）；同一批把 `wizard.sourceMountFailed` 改成中性句、新增 `wizard.sourceMountCancelled` / `wizard.sourceMountNoLetter`（台账 123 条记的是 ISO 挂载缺陷本身，与键数无关）。`log.adminResumeDetails` 带 `{source}` / `{output}` / `{boot}` 三个占位。设计副本整份按发货副本覆写、行尾随发货侧取 LF（645 行），此后两侧字节相等。注：本文件早前写过的「409 叶」与「409 → 411」都不成立，两次读的不是同一版（键已删、行尾已换成 LF）。`sourceMissingBoot` / `sourceMissingBoth` / `sourceMissingFolder` / `sourceMountFailed` 四条只在发货侧被界面用到，键表里照样带五语值；`toolbar.utilities` 五语均已删净（2027-01-01）；`buildDescIdle` / `readyHint` / `logEmptyHint` 三处「8 个步骤 / Eight steps / 8 つ / 8단계 / восемь шагов」按 11 步改为 11（2027-01-01，五语同改）；zh-CN 两条描述已补（第 8 节第 6 条）；`locale.followSystem` 为 4.6 新增键（五语齐备）；`planMeta` 五语删掉多余的加号，ru 的约数改 `около`（2027-01-01，第 8 节第 19 条）；新增 `wizard.buildPhase`（2027-01-01，第 8 节第 23 条）与 `wizard.sourceDetachPending`（同日，第 37 条）。`steps[]` 由 `gpui/build_steps.py` 与三态表一起生成，不要手改。~~计数口径由 `i18n::KEY_COUNT`（398）与 `i18n::STEP_COUNT`（11）断言~~ —— `KEY_COUNT` 随根 `src\` 在 `204dbc1` 一并删除，现在没有这个常量；**只有一个口径：411 叶 ×5 语**，两份文件字节相同；发货副本 `BanaPE-gpui\app\assets\i18n` 为唯一真源，设计副本只许跟着改、不许反向同步（§8 第 43 条）。
- `gpui/assets/build-steps-three-state.json`：构建 **11 步** × `pending` / `active` / `done` × 5 语，另附 `engineSteps`（序号、引擎名、权重、累计区间）供进度表核对；键路径 `locales.<locale>.steps[]`，每项 `name` / `pending` / `active` / `done`。唯一手改源是 `gpui/build_steps.py`：`python gpui/build_steps.py` 同时重写本文件与 5 份 i18n 的 `steps[]`，两者不会漂移。
- 图标路径表源文件：`gpui/assets/icons.json`（24px 栅格、`viewBox` 24、`stroke-width` 1.6、round cap/join、无填充）。它是一次性从已退役的 Vue 工程 `BanaPE/src/components/AppIcon.vue` 导出的，那个仓已经不在了 —— 以后只读这份 JSON，不要再回读 Vue 源。
- 键表指纹（2027-01-01 17:28 取钟，sha256 前 12，两份文件逐字节相同、LF 行尾）：en 20,670 `C43E9267A4B9` / zh 20,672 `E2C49F8C89B0` / ja 24,973 `B73E7857E7B2` / ko 22,677 `D3570E9381DB` / ru 29,006 `D61275F8B9CC`（411 叶；删 `adminResumed`、加 `adminResumeDetails` + `sourceMountCancelled` + `sourceMountNoLetter`，五语 `sourceMountFailed` 改中性句，台账 123 / 135 条）。16:30 那组（409 叶、en 21,007 `172238AC2118` … ru 29,126 `13EA60EF59BD`，当时两侧为 CRLF）随键与行尾变更作废，只留作历史；16:07 那组（405 叶、en 19,859 `137cfeb29b35` … ru 27,546 `90ee4ed2bffe`）、15:50 那组（en 19,858 `60991FE0CED3` … ru 27,544 `8A0BBE408333`）与 15:22 那组（404 叶、en `7F1B0C145561` … ru `1E434E4C6CFD`）均已作废。同日更早列过的所有「设计树 / 随包树」两组数与 398 / 399 / 400 / 403 / 404 / 409 双数记号全部作废，不再列表。`build-steps-three-state.json` 12,320 `859999D6D26A`；`assets/build-steps-source.json` 10,217 `454B5E90F178`（步骤五语表，脚本不再自带文案，第 8 节第 32 条）。`python scripts/gate.py --level pre-commit` → **15 passed / 0 failed**（2027-01-01 第 ③ 段收口；`copy guard` 报 `50 script(s)/template(s) under gpui spell no copy`，同日归零后棘轮常量已删、判据改为 `hits != 0` 即红，见下条）；`--only i18n` → exit 0，411 叶 ×5，且两份文件字节相同。`wizard.emptySourceDesc` 与 `wizard.pickSourceBtn` 两键五语已在两棵树同值（第 8 节第 29 / 35 条，按次提权口径）。量宽（13.5px / 600，`BanaPE-NotoSansSC-VF`）：`emptySourceDesc` en 912.5 / zh 673.7 / ja 1004.8 / ko 818.7 / ru 977.1 px（旧 zh 文案 994.7），五语上限从 ru 换到 ja；zh 在空态栏内实测 2 行（墨宽 456 / 180），A01 / A02 / A04 / B01 四帧已重出并重测，见 `screenshot-baseline.md` §5 / §6 / §7.4。
- `gpui/assets/fonts/`：四支随包子集 VF（`BanaPE-Noto{Serif,Sans}{SC,KR}-VF.ttf`，见 3.2）；`static/` 为 12 支静态字重实例。生成脚本 `gpui/subset_fonts.py`（子集化，依赖 fonttools）与 `gpui/static_weights.py`（切静态实例）。
- 视觉基准：`../assets/v14/*.png`；设计稿：`../ui-flow-v14.html`。
- `gpui/v15-*.png`：按本规格重出的设计稿，逐条对上 `baseline:A0x`（`v15-empty-a01.png` = A01、`v15-build-steps.png` = A09/A10 共用的 11 格步骤区样张（图例已于 2027-01-01 撤掉，第 41 条）、`v15-a02-hover.png` = A02、`v15-a03-source.png` = A03、`v15-a04-error.png` = A04、`v15-a05-plans.png` = A05、`v15-a06-custom.png` = A06、`v15-a07-tree.png` = A07、`v15-a08-review.png` = A08、`v15-a09-ready.png` = A09、`v15-a10-building.png` = A10、`v15-a11-done.png` = A11、`v15-a12-settings.png` = A12、`v15-a13-test.png` = A13、`v15-a14-about.png` = A14；A 组 14 张已齐）。源 HTML 在 `gpui/templates/`（见下条），出图脚本仍在 `A:\tmp\banape-gpui\v15\`（`gen_c_more.py` / `resrc_copy.py` / `reshoot_ab_rail.py` 等，临时区、不进仓）；`screenshot-baseline.md` §5.15 收录本轮实测对照值。
- `gpui/templates/`（2027-01-01 起）：**45 个出帧壳**，与 `gpui/v15-*.png` 一一对应，逐字节从临时区原样搬入（第 ① 段：内容一个字符没改，只换位置）。`manifest.json` 记每个帧用的壳、viewport、locale 与壳的 sha256 前 12（`shell_sha256_12_stage1` 保留第 ① 段搬入时的值作对照，`shell_sha256_12` 随改写刷新 —— 2027-01-01 参数化改造后 35 个壳变了）。第 ① 段验收：从仓库内这份壳重渲染，与已交付的 45 张逐张比 **45 / 45 diff 0**。
- `gpui/render.py`（同上）：交付的出图器。读 `templates/manifest.json`，把壳里的 `@@<key>@@` 解析出来再交给 Chrome。取值的优先级写死在 `values_for()`：i18n（该帧 locale）→ `language.autonym`（`assets/languages.json`）→ `buildStep.<i>.<state>`（`assets/build-steps-source.json`，第 32 条同一份 fixture）→ `components.<id>.feature.<n>`（`assets/components.json`）→ `engineLog.<id>`（`assets/engine-log.json`）。`--check` **第一步先自校 manifest**：逐条算壳的 sha256 前 12 位与 `shell_sha256_12` 比，不符就列出「壳 → 帧」并 exit 2（壳改过但账没刷新，像素比对看不出来），通过后才逐像素比 `gpui/v15-*.png`；`--only` 只出指定帧，`--out` 指到 `A:\tmp` 下。占位符只有三种形态：`@@key@@`；`@@key?br@@` / `@@key?join@@`（值里的 `\n` 必须由壳指定怎么落，见 §3.3，漏写或单行值乱写都非零退出）；`@@key|arg1|arg2@@`（位置参数，第 n 个填值里第 n 个 `{hole}`，个数必须等于洞数，只许字面量、不许 `@@` 嵌套 —— 第 42 条）。2027-01-01 第 ③ 段收口：137 个 i18n 值 + 94 处参数化 + 91 行日志 fixture + 44 个 autonym + 157 格步骤状态 + 19 处组件条目/图例撤出，`--check` 复归 **45 / 45 diff 0**（原文 `45 frame(s), 0 problem(s), out A:\tmp\banape-frames-9pce7wdj`，exit 0）。
- 模板里的文案（`templates/**`）：2027-01-01 第 ③ 段收口后实测 3 处 / 3 行（`a03-source.html` 的 `已检测到：`；`c05-plans-ru.html` / `c10-tree-ru.html` 的 `30 компонентов` / `31 компонентов`），同日这最后三处已清掉，实测 **0 处 / 0 行**（50 scripts/templates）。`scripts/gate.py` 的棘轮常量 `TEMPLATE_COPY_CAP` 与 `TEMPLATE_COPY_SLACK` 于 2027-01-01 删除，理由：迁移完成，剩下的路只有从 i18n 读；判据改为 `hits != 0` 即红——检查本体保留（剥 `#` 注释与 docstring、命名白名单、自破用例），下次谁往壳里写一句文案就会红。删除日期与原因记在 `BanaPE-gpui/docs/gate-baseline.md` 的 copy guard 行。历史值（仅备查）：356 处 / 295 行（搬入时）→ 299 / 258（参数化后）→ 240 / 199（日志 fixture 前）→ 60 / 37（日志 fixture + autonym 后）→ 3（收口后）→ 0（2027-01-01）。
- `gpui/templates/` 的文件名已把旧壳名归一到帧名（2027-01-01 16:15，`templates/manifest.json` 的落盘时间）：45 个壳一律用帧名，`-rA1` / `-rB1` / `-r3` / `-r5` 后缀全去，按语言简写的旧名（`c-ru.html` 一类）改成 `c05-plans-ru.html` 这一形；`build-steps.html` 不动。只动文件名、`manifest.json` 的 `shell` 与 `placeholders.json` 的 `shells` 三处，壳内容 0 字符改动，PNG 一字节未动，改完 `--check` **45 / 45 diff 0** 且 manifest **45 / 45 哈希一致**。合并重复壳按像素判（`a03-source` 与 `-rA1` 逐像素相同那类），不按名字或结构相似判。
- `gpui/v15-b0*.png`：窄窗（800×600）稿，`v15-b01-empty.png` = B01、`v15-b02-tree.png` = B02、`v15-b03-review.png` = B03、`v15-b04-building.png` = B04、`v15-b05-settings.png` = B05；骨架实测 75 / 95–780 / 86–789 / 530–589，逐条见 `screenshot-baseline.md` §6。A 组 14 张与 B 组 5 张的左轨小标在 2027-01-01 按 §3.3 的 0.04em 重出（第 8 节第 22 条）—— 除小标本体，19 张里只有 A05（`min-height` 生效后卡高 124、整列 126–523）与 B04（日志 4 行、行距 21）跟着变了。
- `gpui/v15-c0*-plans-*.png`：五语（1120×740）稿，`v15-c01-plans-en.png` = C01、`v15-c02-plans-zh-CN.png` = C02、`v15-c03-plans-ja.png` = C03、`v15-c04-plans-ko.png` = C04、`v15-c05-plans-ru.png` = C05；三卡与标签行实测见 `screenshot-baseline.md` §7。长语言下卡片按内容长高，标签行按 §6.2 的收放规则处理。
- `gpui/v15-c06…c25-*.png`：C 组扩三屏 × 5 语，共 20 张（`c06`–`c10` 树页 `-tree-`、`c11`–`c15` 构建运行态 `-build-`、`c16`–`c20` 构建完成态 `-build-done-`、`c21`–`c25` 设置页 `-settings-`，语序 en / zh-CN / ja / ko / ru）。构建给两态是因为二位数前缀 `[步骤 10/11]` 与完成语只在完成态出现。实测见 `screenshot-baseline.md` §7。树页详情栏只画键支撑内容，`该组件的作用` 三条无 i18n 键，见 §6.2 末条。
- `gpui/i18n-lengths.md`：五语文案逐槽位宽度与换行点（宽度按 v14 字体栈逐字量得），排版与像素对比的断言来源。
- `gpui/screenshot-baseline.md`：截图基线清单（51 条），pre-release 像素对比用。

- **脚本改文件的写法（2027-01-01 立的规，因本文件被清空而定）：** 读全量 → 在内存里改 → 写同目录临时文件 → `os.replace()` 原子替换。禁止先 `open(path, "w")` 再算替换文本：那样替换一旦抛错，文件已经空了。这条同样适用于 `BanaPE-gpui`。本目录的 `render.py`、`build_steps.py`、`subset_fonts.py` 与 `A:\tmp\stage5\` 下的改写脚本都按此写法。

## 11. 恢复声明

- **恢复日期**：2027-01-01 16:47–16:55（16:19 一次脚本改写把本文件清空、随后被删；本文件不是 git 仓、无备份，从运行轨迹重建）。
- **恢复基线 sha256 前 12：`09A22A004279`**（这一行记的是本段加入前的整文件哈希；本段写进来以后整文件必变，当前值记在 `A:\tmp\stage5\SPEC.provenance.md` 顶部的「当前 sha」一行）。下次谁改完都能比：改之前对一下这里，改之后把新值同步到那份文件。
- **取自较早整读的章节**（未逐字核对，16:19 前可能还有别的措辞）：§1、§2、§3、§4.1–§4.4、§5、§6.1–§6.3、§6.5、§7。
- **按台账重写的条款**：§4.5 / §4.6（从 480 行快照整段插回）、§6.4 的内距段、§8 第 46–48 条、§10 的 411 叶与指纹段、归名段、写入规则那条、本声明。
- 一句话：上面两类段落的措辞可能与 16:19 之前不同；凡是要被代码或别的文档引用的条款，先按小节号在本文件里核一遍，别信旧的行号。

## 12. 附：阿语 RTL 镜像规则候选（**候选，待 A 闸结论**）

本节是纯规则候选，**不是已实现的版面**：阿语键表未落、帧未出、壳未改。前提是 GPUI 0.3.0 能排阿语（连写 / RTL / 混排）——这一条由 A 的最小样例回答，答案回来之前本节任何一条都不许进代码。

出处只有四份，其余一律标「本项目自定义」：Material《Bidirectionality》（should-mirror / should-not-mirror 清单）、Apple HIG《Right-to-left》（对齐与界面镜像）、UAX #9《Unicode Bidirectional Algorithm》（bidi 重排与标点镜像）、CSS Logical Properties（`inline-start` / `padding-inline` 这类逻辑侧）。这四份都没有直接规定的项，本节自己定，并明写「本项目自定义」。

| 项目 | 翻 / 不翻 | 理由 | 依据 |
| --- | --- | --- | --- |
| 整页布局与阅读起点 | 翻 | 起手在右，primary 侧随书写方向 | Apple HIG《Right-to-left》；CSS Logical Properties |
| 侧栏 `rail-step`（现在左侧，`padding-left:18px`） | 翻到右缘 | 步骤序列方向随书写方向 | Material《Bidirectionality》镜像导航 |
| 激活项 3px 强调条与圆角 `14px 0 0 14px` | 翻成 `0 14px 14px 0` | 强调条贴侧栏内侧，侧栏换边它跟着换 | 本项目自定义（只定圆角值） |
| 命令栏按钮序（主按钮在右） | 翻 | 主按钮贴阅读终点一侧 | Apple HIG；按钮间 `gap` 不变（本项目自定义） |
| `.spread` 两列（左列 309 + 卡 628 + 列距 25） | 翻 | 起点列在右；列宽与列距不变 | 本项目自定义 |
| 进度卡 `padding 14 15 2` 的左右 | 数值不翻 | 横向 15 / 15 对称，视觉不变 | 语义改写成 `padding-inline 15` |
| `.cell` 右内距 12 + 右格线 | 翻到左 | 名字位从格内起点算，换边后仍为 136（扣同一个 12 + 1） | 本项目自定义 |
| 格内 `align-items:flex-start` | 翻到右缘 | 标记贴格内起点，不是恒定贴左 | 本项自定义（flex 起点随 `direction`） |
| 进度环（顺时针、12 点起） | **不翻** | 环形指示不镜像，环心是数字读数 | Material《Bidirectionality》media / progress 不镜像；「阿语读者期望逆时针」无标准出处，**保持顺时针由本项目自定义** |
| 线性进度条 | 翻 | 线性条有明确起终点，方向语义成立 | Material 同页（线性进度镜像） |
| 方向性图标：返回 / 前进 / chevron / 折叠三角 | 翻 | 方向语义本身 | Material should-mirror 清单 |
| 非方向性图形：勾、叉、转圈、齿轮、刷新环、主按钮实心三角（`a09-ready.html:248` `M7 4.5l12 7.5-12 7.5z`） | **不翻** | 状态符号与播放隐喻不随方向变 | Material should-not-mirror（media playback 不镜像） |
| 数字、路径、版本号、百分比（`E:\sources`、`v0.1.0`、`100%`、`741`、`[步骤 6/11]`） | 不翻，**钉 LTR 岛** | 不隔离会被 bidi 切成 `out\E:` | UAX #9 + `dir="ltr"` / `unicode-bidi:isolate` |
| 日志区整块 | **整块 `dir=ltr`** | 内容全是路径、命令行、`[步骤 n/11]`，混排只会坏 | 本项目自定义（按 UAX #9 的隔离原则） |
| 正文段落 | 右对齐（RTL 默认） | 段落起点在右 | Apple HIG；标题里带路径的仍走 LTR 岛（本项目自定义） |
| `.folio`（标题栏中段）与 `align-self:center` 的卡 | **不翻** | 居中与方向无关 | 本项目自定义 |
| 滚动条 | 翻到左 | 滚动条侧由 `direction` 决定；5.4 的轨道 / thumb / 宽度不变 | CSS Overflow / 逻辑属性 |
| 混排断行与标点 | 句读随段落方向（RTL 段里句号视觉在左端）；路径与数字串不断行；成对标点镜像、引号配对不镜像 | 断错一次就是一条读不通的路径 | UAX #9（成对标点镜像）；「不断行」由本项目自定义 |
| 字号 | **先不定** | 阿语 x-height 与拉丁不同，12.5 够不够得排出来再量 | 本项目自定义（待 A 闸后量） |

**已定 4 项（不依赖 A 的闸）**：进度环不镜像（`view.rs:117` 起角与 sweep 写死在 canvas）；非方向性图标不翻（勾 / 叉 / 齿轮 / 刷新环 / 主按钮三角）；folio 居中（`.absolute()` + 50%）；线性进度条——产品无此元素，若引入需另裁。
**闸已答：不能。** GPUI 0.3.0 缺基础方向与 bidi 重排：shaping 正常（纯阿语连写不散形），但 `gpui-0.3.0/src/styled.rs:117` 只有 `text_align()`、没有 direction 样式方法；`gpui_platform_windows-0.3.0/src/*.rs` 搜 `SetReadingDirection|ReadingDirection` 0 命中；该 crate `direct_write.rs:2397–2398` 的用例注释自写 `Lines have a left-to-right base direction`。混排 `المسار E:\sources جاهز 100%` 实渲成 `المسار E:\sources 100 جاهز%`，`%` 离开数字贴到 `جاهز` 旁；`TextAlign::Right` 只把行推到右缘，词序与断行点仍按 LTR。**所以其余 15 项当前是前置能力缺失、不可落**，不是待裁决。上表不删：它不是错数，是补齐能力后的落地清单。

**补齐条件（缺一不可）**：① 上游给 direction 样式方法；② Windows 后端调 `SetReadingDirection`。这不是补字形、也不是补翻译——字形与译文都不缺，缺的是方向与重排。

**影响面**：补齐后可直接落的 5 项——左轨到右、命令栏按钮组反序、圆角与 3px 约定条换边、内距换边、滚动条到左；闸答不改变已定的 3 条——进度环不镜像、非方向性图标不翻、folio 居中；线性进度条仍按第 172 条：无此元素，若引入需另裁。

**闸的结论（已答，不是待答）**：① 方向没有、shaping 有——连写不散形，缺的是基础方向与 bidi 重排（论证与源码位置见上）；⑦ 阿语字号档**已裁：不许单开**——12.5 / 1.3 全档唯一，不因语言分叉（台账 175 条）。

**若决定 fork 补齐，这些是实现时必须先定的事**：② `dir` 是布局属性还是逐 run 属性——**未答，fork 时自定**；③ LTR 岛在 GPUI 里怎么表达（等价 `unicode-bidi:isolate` 的东西存不存在）——**未答，fork 时自定**；这两条是上游 API 设计问题，A 答不了，只有决定自己补的那一天才有答案。④ 图标镜像靠资源还是 `transform`、⑤ 滚动条位置由框架给还是自绘、⑥ RTL 下的折行点（`whitespace_normal` 等价物）——**未答**，属实现选择加行为验证。

本节引用的数（136、`gap 2`、格高 60、`padding 14 15 2`）都取自 §6.4，不在这里另立一套；RTL 落地时改的是侧与对齐，不改这些数。
