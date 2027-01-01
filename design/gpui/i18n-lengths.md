# BanaPE GPUI · 五语文案长度表（v15 排版依据）

宽度按 v14 的 CSS 字体栈逐字取族量得：拉丁与西里尔走系统 Segoe UI Variable Text 的 advance，中日韩走随包 Noto 静态实例（SC 500 / 600，`ko` 用 KR 实例），serif 角色连拉丁也走 Noto Serif SC；因此数字是渲染实际宽度，不是字数估算。占位符按最宽现实值填充（`{count}`=71、`{size}`=1491、`{path}`=`D:\BanaPE_Out\WinPE_2027_x64.iso`）。

档位可用宽：Wide 1120（轨 92、内容 127–1088 共 962）、Compact 1040、Narrow 800（轨 76、内容 95–780 共 686）。键数一律写 flat 口径（`scripts/gate.py` 的 `flat_keys`）：**各语 409 叶，五语同数**，两份 i18n 逐字节相同（旧的 399 / 403 / 404 双数记号作废，见 `SPEC.md` §8 第 43 条）。

## 左轨步骤名（rail_step）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 功能方案 | 48 / 44 | 1 | 1 | 1 |
| en | Features | 46 / 42 | 1 | 1 | 1 |
| ja | ソース | 36 / 33 | 1 | 1 | 1 |
| ko | 소스 | 24 / 22 | 1 | 1 | 1 |
| ru | Проверка | 56 / 51 | 1 | 1 | 1 |

**五语上限**：ru 56px（窄窗 51px）→ 列宽下限建议 58px / 窄窗 53px；可用宽 76 / 72 / 60px，行数 1 / 1 / 1。

## 方案行方案名（plan_name）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 全能工作台 | 105 / 90 | 1 | 1 | 1 |
| en | Daily maintenance | 198 / 170 | 1 | 1 | 1 |
| ja | フル ワークベンチ | 173 / 149 | 1 | 1 | 1 |
| ko | 일상 유지보수 | 131 / 113 | 1 | 1 | 1 |
| ru | Ежедневное обслуживание | 303 / 260 | 1 | 1 | 1 |

**五语上限**：ru 303px（窄窗 260px）→ 列宽下限建议 305px / 窄窗 261px；可用宽 562 / 562 / 452px，行数 1 / 1 / 1。

## 方案行描述（plan_desc）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 在精简基础上加入完整网络、声音、中文输入法和常用工具，适合绝大多数维护工作。 | 475 / 456 | 1 | 1 | 2 |
| en | Adds full network, sound, Chinese input and everyday tools. The right pick for most maintenance work. | 584 / 561 | 2 | 1 | 2 |
| ja | リモート デスクトップ、Bluetooth、メディア、Office アプリも追加し、持ち運べるシステムとして使えます。 | 622 / 597 | 2 | 2 | 2 |
| ko | 전체 네트워크, 사운드, 중국어 입력, 일상 도구를 더했습니다. 대부분의 유지보수 작업에 알맞습니다. | 553 / 531 | 1 | 1 | 2 |
| ru | Только загрузка, дисковые утилиты и основы. Самый маленький образ — для установки Windows и срочного ремонта. | 710 / 682 | 2 | 2 | 2 |

**五语上限**：ru 710px（窄窗 682px）→ 列宽下限建议 712px / 窄窗 683px；可用宽 562 / 562 / 452px，行数 2 / 2 / 2。

## 方案事实列（plan_meta）

| 语言 | 最长文案（`71` / `1491` 代入） | 宽 px（Wide 12 / Narrow 11，weight 600，tracking 0.005em） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | `71 项 · 约 1491 MB` | 110.5 / 101.2 | 1 | 1 | 1 |
| en | `71 items · ~1491 MB` | 117.5 / 107.7 | 1 | 1 | 1 |
| ja | `71 項目 · 約 1491 MB` | 122.5 / 112.3 | 1 | 1 | 1 |
| ko | `71개 항목 · 약 1491 MB` | 126.4 / 115.8 | 1 | 1 | 1 |
| ru | `71 эл. · около 1491 МБ` | 133.8 / 122.6 | 1 | 1 | 1 |

**五语上限**：ru 133.8px（窄窗 122.6px）→ 文本盒 139 / 127 仍然够，列宽 142 不动；可用宽 116 / 116 / 112px，五语 Wide 都落一行。

去掉 `planMeta` 里多余加号后的宽度变化（同法实测）：zh / ja / ko −7.0、en −8.5、ru **+22.4**（`~` 换成 `около`）。ru 因此从最窄变最宽，但 133.8 仍在 139 内，没有触发列宽调整。

## 命令栏主按钮（primary）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 下一步：选择功能 | 108 / 108 | 1 | 1 | 1 |
| en | Next: choose features | 133 / 133 | 1 | 1 | 1 |
| ja | 次へ：機能を選ぶ | 108 / 108 | 1 | 1 | 1 |
| ko | 다음: 기능 선택 | 92 / 92 | 1 | 1 | 1 |
| ru | Далее: проверка вывода | 159 / 159 | 2 | 2 | 2 |

**五语上限**：ru 159px（窄窗 159px）→ 列宽下限建议 160px / 窄窗 160px；可用宽 138 / 138 / 138px，行数 2 / 2 / 2。

## 命令栏状态文本（cmd_status）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 输出到 D:\BanaPE_Out\WinPE_2027_x64.iso | 245 / 245 | 1 | 1 | 1 |
| en | Output: D:\BanaPE_Out\WinPE_2027_x64.iso | 251 / 251 | 1 | 1 | 2 |
| ja | 出力先 D:\BanaPE_Out\WinPE_2027_x64.iso | 245 / 245 | 1 | 1 | 1 |
| ko | 출력 위치 D:\BanaPE_Out\WinPE_2027_x64.iso | 261 / 261 | 1 | 1 | 2 |
| ru | Ежедневное обслуживание · Компонентов: 71 | 272 / 272 | 1 | 1 | 2 |

**五语上限**：ru 272px（窄窗 272px）→ 列宽下限建议 274px / 窄窗 274px；可用宽 400 / 380 / 250px，行数 1 / 1 / 2。俄语状态行 2027-01-01 改标签形（`wizard.planComponents` = `Компонентов: {0}`，SPEC §8 第 47 条），宽度按 `v15-c05-plans-ru.png` 重测：文字墨迹 x 139–410、宽 272，圆点另占 122–128。

## 构建阶段文案（build_phase，`wizard.buildPhase`）

按 `{current}`=11、`{total}`=11 取最宽值，墨迹宽在 `gpui/v15-c1*-build-*.png` 上量（12px / 600）：

| 语言 | 值 | 墨宽 px | 右缘 | 行数 |
|-|-|-|-|-|
| zh-CN | 第 11 / 11 步 · 保持 BanaPE 打开 | 340 | 966 | 1 |
| en | Step 11 / 11 · Keep BanaPE open | 335 | 960 | 1 |
| ja | ステップ 11 / 11 · BanaPE を開いたまま | 339 | 965 | 1 |
| ko | 11 / 11 단계 · BanaPE를 열어 두세요 | 342 | 968 | 1 |
| ru | Шаг 11 / 11 · Не закрывайте BanaPE | 351 | 976 | 1 |

**五语上限**：ru 351px，起点 x 626，卡右内缘 1088 − 内距 → 余量 ≥ 100px，五语都单行。这个键取代了「`stepOf` + `buildDescRunning` 拼装」的写法：拼出来的 zh 是「第 3 步，共 11 步 · 正在构建，请保持 BanaPE 打开」，比设计稿长且语气不同。

## 构建步骤名（build_step_name）

| 语言 | 最长文案 | 宽度 px（12.5 实测） | 窄档四列余量 |
|-|-|-|-|
| zh-CN | 提交 WIM 映像 | 83 | 68 |
| en | Export optimized WIM | 122 | 29 |
| ja | WIM イメージをマウント | 139 | 12 |
| ko | 최적화 WIM 내보내기 | 118 | 33 |
| ru | Копирование boot.wim | 132 | 19 |

**预算**：窄档 800 的卡片实测 685 → 扣 `.build-card` 横向内距 14×2 与 1px 边框得内宽 655 → 四列 pitch 163.75 → 扣 `.cell` 右内距 12 与 1px 右边线，名字文本位 **150.75**。五语最宽 ja 139，余 **11.75**：四列放得下，没有省略号（帧实测 + 无约束对照，`SPEC.md` §8 第 44 / 45 条；证据帧 `A:\tmp\stage5\evidence\v15-b04-building-ru-800x600.png`，不进 45/45）。Wide 可用宽 187。

**规则**：改任何一条步骤名文案都要重核这张表——余量只有 12px，换一个长词就爆；暂不为这条加门禁检查。窄档列数定四列后撤 `BUILD_STEPS_COLS_NARROW`，`tokens.rs` 写「构建格窄档与宽档同列数」。

## 构建步骤说明（build_step_desc）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 正在挂载 Windows 映像... | 132 / 132 | 1 | 1 | 1 |
| en | Applying component patches... | 162 / 162 | 1 | 1 | 2 |
| ja | Windows イメージをマウントしています... | 221 / 221 | 2 | 2 | 2 |
| ko | Windows 이미지를 마운트하는 중... | 181 / 181 | 1 | 1 | 2 |
| ru | Настройка системных параметров... | 196 / 196 | 2 | 2 | 2 |

**五语上限**：ja 221px（窄窗 221px）→ 列宽下限建议 222px / 窄窗 222px；可用宽 187 / 187 / 149px，行数 2 / 2 / 2。

## 组件树标签（tree_label）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | DWM 桌面窗口管理器 | 133 / 119 | 1 | 1 | 1 |
| en | DWM (Desktop Window Manager) | 212 / 188 | 1 | 1 | 1 |
| ja | DWM (デスクトップウィンドウマネージャ) | 264 / 235 | 1 | 1 | 1 |
| ko | DWM (데스크톱 창 관리자) | 163 / 145 | 1 | 1 | 1 |
| ru | Предустановленные приложения UWP | 250 / 222 | 1 | 1 | 1 |

**五语上限**：ja 264px（窄窗 235px）→ 列宽下限建议 265px / 窄窗 236px；可用宽 490 / 490 / 320px，行数 1 / 1 / 1。

## 分类名（cat_label）

| 语言 | 最长文案 | 宽 px（Wide / Narrow 字号） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | ADK 可选组件 | 85 / 75 | 1 | 1 | 1 |
| en | System Components | 126 / 112 | 1 | 1 | 1 |
| ja | システム コンポーネント | 152 / 135 | 1 | 1 | 1 |
| ko | ADK 선택 구성 요소 | 119 / 106 | 1 | 1 | 1 |
| ru | Стандартные программы | 162 / 144 | 1 | 1 | 1 |

**五语上限**：ru 162px（窄窗 144px）→ 列宽下限建议 163px / 窄窗 145px；可用宽 300 / 300 / 220px，行数 1 / 1 / 1。

## 字段提示与说明（hint_line）

| 语言 | 最长文案 | 宽 px（13.5 / 600，Narrow 12.5） | Wide 行数 | Compact 行数 | Narrow 行数 |
|-|-|-|-|-|-|
| zh-CN | 选 Windows 的 ISO 文件，或 install.wim 所在的文件夹。ISO 由 BanaPE 挂载，挂载时会请求一次管理员确认。 | 673.7 / 623.8 | 2 | 2 | 2 |
| en | Pick the Windows ISO file, or the folder that holds install.wim. BanaPE mounts the ISO itself; mounting asks for administrator approval once. | 912.5 / 844.9 | 2 | 2 | 2 |
| ja | Windows の ISO ファイル、または install.wim のあるフォルダーを選んでください。ISO は BanaPE がマウントします。マウント時に管理者の確認を一度求めます。 | 1004.8 / 930.4 | 2 | 2 | 2 |
| ko | Windows ISO 파일 또는 install.wim이 있는 폴더를 선택하세요. ISO는 BanaPE가 탑재합니다. 탑재할 때 관리자 확인을 한 번 요청합니다. | 818.7 / 758.1 | 2 | 2 | 2 |
| ru | Выберите ISO-файл Windows или папку с install.wim. BanaPE монтирует ISO сам; при монтировании запросит права администратора один раз. | 977.1 / 904.7 | 2 | 2 | 2 |

**五语上限**：ja 1004.8px（窄窗 930.4px）→ 列宽下限建议 1005 / 931px。行数只有 zh 是实测（A01 与 B01 各 2 行，墨宽 456 / 180，见 `screenshot-baseline.md` §5.1 / §6），其余四语按同一槽位宽度推导、尚未出图，不作门禁值。宽度口径是 13.5 / 600（窄窗 12.5 / 600），值取自 `BanaPE-NotoSansSC-VF` 的可变字重轴。落 ISO 文案前的旧 zh 文案在同一字号同一字体下是 994.7px、实测 3 行（A01 357–368 / 378–389 / 400–411）。

按次口径（「首次」→「挂载时」，`SPEC.md` §8 第 35 条）重算后：zh +40.7、en +0.5、ja +92.8、ko +33.7、ru +10.1。ja 与 ko 的「一度だけ」/「한 번만」去掉强调副词、只留「一度」/「한 번」——强调不是「一次」这个事实本身，省掉不改变含义（去掉前 ja 1031.8 / ko 832.2）。

主按钮 `wizard.pickSourceBtn`（13.5 / 600）：en `Choose source…` 109.2、zh `选择源…` 54.0、ja `ソースを選択…` 93.8、ko `원본 선택…` 70.5、ru `Выбрать источник…` 141.5；旧 zh 值 `选择文件夹…` 81.0。A01 按钮带实测 430–474、墨 706–843（宽 138，含图标与内距）；B01 386–428、墨 375–500（宽 126）。

## 语言胶囊（按内容取宽，上限 109）

| 语言 | 胶囊文字 | 文字宽 px | 胶囊宽 px |
|-|-|-|-|
| en | English | 40.5 | 97.5 |
| zh-CN | 简体中文 | 50.0 | 107.0 |
| ja | 日本語 | 37.5 | 94.5 |
| ko | 한국어 | 37.5 | 94.5 |
| ru | Русский | 47.0 | 104.0 |

**五语上限 107px**（Русский 最宽；胶囊宽随语言名自适应，不设固定宽）。标题栏 800px 窄窗预算：瓷印 30 + gap 9 + 字标 59 + 版本胶囊 ~44 + 语言胶囊 107 + 间距 10 + 三键 3×42=126，合计 385px，余 415px。

## 换行点（Compact 与 Narrow 档）

| 槽位 | 语言 | 档位 | 可用宽 | 断点字符序 | 第一行结束于 | 第二行开头 |
|-|-|-|-|-|-|-|
| plan_desc | zh-CN | Narrow | 452 | 37 | …多数维护工作 | 。… |
| plan_desc | en | Narrow | 452 | 82 | …or mos | t mainte… |
| plan_desc | ja | Compact | 562 | 56 | …ムとして使え | ます。… |
| plan_desc | ja | Narrow | 452 | 46 | …し、持ち運べ | るシステムとして… |
| plan_desc | ko | Narrow | 452 | 47 | …유지보수 작 | 업에 알맞습니다… |
| plan_desc | ru | Compact | 562 | 89 | …indows |  и срочн… |
| plan_desc | ru | Narrow | 452 | 72 | …— для  | установк… |
| plan_meta | en | Narrow | 112 | 20 | …1491 M | B… |
| plan_meta | ja | Narrow | 112 | 18 | …1491 M | B… |
| plan_meta | ko | Compact | 116 | 18 | …+1491  | MB… |
| plan_meta | ko | Narrow | 112 | 18 | …+1491  | MB… |
| primary | ru | Compact | 138 | 19 | …ка выв | ода… |
| primary | ru | Narrow | 138 | 19 | …ка выв | ода… |
| cmd_status | en | Narrow | 250 | 39 | …x64.is | o… |
| cmd_status | ko | Narrow | 250 | 36 | …_x64.i | so… |
| cmd_status | ru | Narrow | 250 | 37 | …мпонен | тов… |
| build_step_desc | en | Narrow | 149 | 25 | …patche | s...… |
| build_step_desc | ja | Compact | 187 | 19 | …マウントして | います...… |
| build_step_desc | ja | Narrow | 149 | 16 | …ージをマウン | トしています..… |
| build_step_desc | ko | Narrow | 149 | 17 | …를 마운트하 | 는 중...… |
| build_step_desc | ru | Compact | 187 | 29 | …аметро | в...… |
| build_step_desc | ru | Narrow | 149 | 24 | …х пара | метров..… |
| hint_line | zh-CN | Compact | 780 | 77 | …的是 ISO | ，先在资源管理器… |
| hint_line | zh-CN | Narrow | 620 | 63 | …dows 安 | 装目录。如果下载… |
| hint_line | en | Compact | 780 | 132 | …le-cli | ck it in… |
| hint_line | en | Narrow | 620 | 106 | …ou dow | nloaded … |
| hint_line | ja | Compact | 780 | 69 | …ックしてマウ | ントします。… |
| hint_line | ja | Narrow | 620 | 57 | …スプローラー | でダブルクリック… |
| hint_line | ko | Narrow | 620 | 59 | …지보수"를  | 그대로 두세요.… |
| hint_line | ru | Compact | 780 | 119 | …го в П | роводник… |
| hint_line | ru | Narrow | 620 | 96 | …ачала  | дважды щ… |

## 标题类键的显式换行

标题档（`PAGE_TITLE`、`SPREAD_PAGE_TITLE`、`PLAN_NAME`）在 i18n 值里可以用 `\n` 指定断行，规则见 SPEC §3.3：`\n` 只放词组边界，渲染层按 `\n` 分行、不二次折行（`white-space: pre-line`），并关掉 `text-wrap: balance`。

| 键 | 语言 | 值 | 行数 | 各行字数 | 左栏 309 内墨宽 |
|-|-|-|-|-|-|
| `wizard.planTitle` | ja | `機能セットを\n選択` | 2 | 6 + 2 | 236 + 79 |
| `wizard.planTitle` | zh-CN | `选择功能方案` | 1 | 6 | 239 |
| `wizard.planTitle` | ko | `기능 세트 선택` | 1 | — | 253 |
| `wizard.planTitle` | en | `Choose a feature set` | 2（词边界） | — | 178 + 210 |
| `wizard.planTitle` | ru | `Выберите набор функций` | 3（词边界） | — | 207 + 124 + 192 |

- 没有 `\n` 的值按容器在词边界折行，行数由容器宽决定，不写进键表。
- 门禁查两件事：任一行字数不超过该档在容器宽内的可容字数；任一行首字不是助词或标点（ja：は・が・を・に・で・と・も・へ・や・の、以及 `。、！？` 一类）。
- 未覆盖：`planDesc` 这类正文键不开 `\n`，ja 在 262px 内仍会出现末行只剩「す。」的孤行，见 `screenshot-baseline.md` §7。

## 状态行（`wizard.planComponents`）

ru 值于 2027-01-01 16:20 定为小写冒号形 `компонентов: {0}`（原来是 `30 компонентов` 的裸数形，属格随数变，
一个模板给不了 `31 компонент`）。状态行 12.5px / 500、行内 `gap 9`、圆点 7px。

| 帧 | 状态行墨迹 x | 宽 | 重出 diff | bbox |
| --- | --- | --- | --- | --- |
| `v15-c05-plans-ru.png`（1120×740） | 271–452 | 181 | 665 px | (311,690)–(412,699) |
| `v15-c10-tree-ru.png`（1120×740） | 178–356 | 178 | 646 px | (218,690)–(316,699) |

- 两帧的差都只在状态行那一行，y 690–699。
- `c15-build-ru` / `c20-build-done-ru` / `c25-settings-ru` 不用该键，diff 0 属正当；带该键的壳共 14 个，其余为 en / zh-CN / ja / ko 帧，屏上字未变。
- 窄档：`.status` 无媒体查询，字号同 12.5px，串宽 181px；窄窗内容 95–780（686），状态行左起约 111，右侧余量 > 400px，不溢出状态带（按帧内含圆点与 `gap` 的整段墨迹算，不按字体度量）。

## 挂载失败提示（`wizard.sourceMountFailed`）

2027-01-01 台账 123 条裁定：句子只说不含因果的事实，真实原因由 `iso.rs` 的错误进日志、底栏结论取那条错误；只有错误码是 `0x80070005` / `E_ACCESSDENIED` 才允许出现「需要管理员权限」。宽档警示条可用宽 962 − 14×2 内距 − 图标 14 − gap 10 = 910 px，单行；下面的数按 13.5px/500 取（`SegUIVar.ttf` 拉丁与西里尔、`BanaPE-NotoSansSC-VF.ttf` 中日、`BanaPE-NotoSansKR-VF.ttf` 韩），句子以发货副本 `BanaPE-gpui/app/assets/i18n` 的实际值为准（2027-01-01 17:20 对齐设计树）。

| 语言 | 现句（中性 + 原因在日志） | 现宽 px | 旧句宽 px | 省下 px | 行数（910 可用） |
|-|-|-|-|-|-|
| en | The ISO could not be mounted. Why is in the log. | 293.2 | 487.7 | 194.5 | 1 |
| zh-CN | ISO 未能挂载，原因已记入日志。 | 192.5 | 253.3 | 60.8 | 1 |
| ja | ISO をマウントできませんでした。理由はログに記録しています。 | 395.0 | 503.0 | 108.0 | 1 |
| ko | ISO를 탑재하지 못했습니다. 이유는 로그에 기록했습니다. | 315.1 | 389.9 | 74.8 | 1 |
| ru | Не удалось смонтировать ISO. Причина записана в журнал. | 370.5 | 542.7 | 172.2 | 1 |

**五语上限**：旧句最宽 ru 542.7 px，现句最宽 395.0 px，910 px 可用宽下单行余 515.0 px，Wide / Compact / Narrow 任何一档都单行；这句不再是宽度瓶颈，换源提示 `wizard.sourceDetachPending`（§8 第 37 条）才是要盯的那条。en 的 `Why is in the log.` 不合语法，建议改 `The reason is in the log.`（改法与五语同步由 A 的 i18n 裁定，本表按现值为准）。
