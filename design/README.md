# BanaPE 设计稿

BanaPE 的设计源在 `gpui/`（SPEC、令牌、模板、随包截图），与决策台账一起放在应用仓库里；应用源码在本仓库的 `../app`。v14 及更早的 HTML 原型与截图留在归档副本 `A:\code\BanaPE-design`，不再随仓库走。

## 1. 版本

| 版本 | 文件 | 发布链接 | 状态 |
|-|-|-|-|
| v14 | `ui-flow-v14.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0h1adwu9 | 当前版本；Cobalt Porcelain v13 编辑跨页基础上把语言胶囊移到标题栏最右侧、窗口控制区左侧 10px，标题栏成「品牌 / 章节 / 语言 / 窗口」四段，编辑跨页、窗口控制角、令牌与全部业务流程不变，已落地到代码，未发版 |
| v13 | `ui-flow-v13.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0fphaj18 | 已被 v14 取代（语言的胶囊右置），只读保留 |
| v12 | `ui-flow-v12.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0gswk6r8 | 已被 v13 取代（Fluent 窗口控制角），只读保留 |
| v11 | `ui-flow-v11.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0ftf2qzs | 已被 v12 取代（Cobalt Porcelain 补完版），只读保留 |
| v10 | `ui-flow-v10.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0ghv2daq | 已被 v11 取代（Cobalt Porcelain 增强版），只读保留 |
| v9 | `ui-flow-v9.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0fu73dmj | 已被 v10 取代（Cobalt Porcelain 精修版），只读保留 |
| v8 | `ui-flow-v8.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0ghfp4jj | 已被 v9 取代（Cobalt Porcelain 编辑风），只读保留 |
| v7 | `ui-flow-v7.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0g2xkhfu | 已被 v8 取代（Cobalt Porcelain），只读保留 |
| v6 | `ui-flow-v6.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0gj4z46x | 已被 v7 取代（Porcelain 浅色），只读保留 |
| v5 | `ui-flow-v5.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0gpjxnks | 已被 v6 取代（Graphite Guided），只读保留 |
| v4 | `ui-flow-v4.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0ghef95k | 已被 v5 取代（Graphite 深色），只读保留 |
| v3 | `ui-flow-v3.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0gkvzh5s | 已被 v4 取代（Aurora 渐变极光），只读保留 |
| v2 | `ui-flow-v2.html` | https://4mkmsav49b2k5.doubao.link/app/app_17n0gs3nj28 | 已被 v3 取代（WinUI / Fluent 浅色），只读保留 |
| v1 | `ui-flow-v1.html` | https://4mkmsav49b2k5.doubao.link/app/app_17kctmu5n3c | 已被 v2 取代，只读保留 |

## 2. 文件

- `ui-flow-v14.html`：单文件设计稿，四个标签页，深链 `#brief`、`#screens`、`#play`、`#spec`；自带暖骨瓷版式，标题用宋体。
  - 改版说明：「为什么语言要放到最右边」（窗口级设置留在左上、左上品牌区被混排两处问题），v14 的三条改动（语言胶囊移到窗口控制区左侧 10px、标题栏四段、窄窗与五语不跳动），标题栏四段结构示意图。
  - 界面总览：15 张 `dist/` 构建的真实截图，可点开放大（四步主流程 6 张、空态 / 关闭悬停 / 组件树 / 辅助页 6 张、关于 / 英文 / 窄窗 3 张）。
  - 交互原型：整份 `dist/` 构建产物内嵌在页内，选文件夹、剪贴板、事件监听换成演示桥接（安装源 `E:\sources`、ADK `C:\Program Files (x86)\Windows Kits\10`、输出目录对话框 `D:\BanaPE_Out`）；窗口最小化 / 最大化 / 关闭在浏览器原型里为安全 no-op，关闭按钮悬停可看到满出血 #C42B1C 红块，语言胶囊位于其左侧 10px。
  - 规范与交付：Cobalt Porcelain 令牌（沿用 v12，无新增颜色）、字阶与布局尺寸（含标题栏四段、右侧集群 `.titlebar-right`、语言胶囊 32px 高 / 右边距 10px、窗口控制 46 / 42px 满高）、WCAG 2.1 AA 实测对比度 27 组（最低 4.72:1）、动效与可访问性、交互规则、v13→v14 差异表、交付状态。
- `ui-flow-v13.html` 及更早版本：旧版提案，只读。
- `A:\code\BanaPE-design\assets\v14\*.png`（归档副本）：v14 截图 15 张，无头 Chrome 1120×740 跑完整流程所得；标题栏均为 v14（品牌 / 居中 folio / 语言胶囊 / 窗口按钮）；`close-hover.png` 为强制关闭按钮 `:hover` 的满出血红块状态，`narrow-800.png` 为 800×600 第 2 步，`locale-en.png` 为英文第 2 步，`2-custom.png` / `2-tree.png` 为树模式与滚动到「输入法」并选中「简体中文输入法」状态，`4-done.png` 为完成态钴蓝封面。
- `A:\code\BanaPE-design\assets\v13\*.png` 及更早版本截图（归档副本）：旧版，只读。
- 为什么 v14 / v13 的截图留在仓库外：`assets\v2..v14` 合计约 24 MB 的迭代截图，只服务追溯（任何一步都不读它们出图，`gpui/screenshot-baseline.md` 才是当前基线的唯一来源），放进仓库就是一份没人读、还会随设计变动漂移的副本。
- `gpui/`：界面层改用 GPUI 重写时的设计依据，由 v14 派生。`gpui/SPEC.md`（不变量、令牌、字体随包、断点与布局换算、网页专有构造替换、界面清单、AccessKit 映射、对 v14 的 8 条修订、验收）；`gpui/tokens.rs`、`gpui/tokens.json`（v14 样式表 `:root` 53 个令牌的同源数据：42 色、4 组阴影、2 圆角、4 字族、1 缓动；`tokens.rs` 另含断点 1040/920、间距刻度、字阶 Role 表、动效常量，是 GPUI 主题表本体）；`gpui/assets/icons.json`（46 个图标路径）、`gpui/assets/i18n/*.json`（5 语键表 376/377）与 `gpui/assets/build-steps-three-state.json`（构建 8 步三态文案 × 5 语）。

## 3. 规则

- 每版一个自包含 HTML，只发布一次并保留链接；旧版只读并标 superseded，不删除。
- 令牌数值以 `gpui/tokens.rs` 为准（源自 v14 样式表，同源副本留在 `ui-flow-v14.html` 的内联原型样式里）；改令牌后回来核对表格。
- 对比度按 WCAG 2.1 AA 实测，正文门槛 4.5:1，实测值写在门槛旁边。
- 截图 `src` 只写 `lark-cli drive +html-image-upload` 返回的 `data.url`，不写本地路径，不内嵌 base64。
- 发布的 v14 页面 id 是 `app_17n0h1adwu9`，更新该页面时带 `--app-id app_17n0h1adwu9`，不带会新建一页；v13 页面 id 是 `app_17n0fphaj18`，只读不再更新。

## 4. 交互原型

- v14 原型冻结：`ui-flow-v14.html` 里内嵌的 `proto-css` / `proto-js` / `proto-mock` 三块是 2027-01-01 之前那次构建的产物，此后不再更新。
- 重建路径已终止：「把 `dist/` 的产物写回三个 `text/plain` 块」这条流程随 Vue 外壳一起删除，本节不再有可执行步骤；要改原型只能改源码再重建外壳，而外壳已不在仓库里。
- 发布 id 仍是 `app_17n0h1adwu9`；更新这一页必须带 `--app-id app_17n0h1adwu9`，不带会新建一页。
