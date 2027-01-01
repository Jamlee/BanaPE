# 真机人工验收单：ISO 挂载、提权重启与构建

这一页只写坐在机器前能看见的确定行为，行号对应 2027-01-01 的工作树（改动后会漂，以内容为准）。
每条记一行：`PASS / FAIL / SKIP`，再记**谁看的、哪台机器、时间、一行证据**。SKIP 必须写原因，**SKIP 不算通过**。

## 0. 前提与观测手段

1. 用**普通用户**启动 `banape.exe`，不要以管理员身份启动。本单按路径记 UAC 次数：挂载 ISO **1 次**（第 1 步）、点「开始构建」时自我提权重启 **1 次**（第 2 步），**一次完整构建会话合计 2 次**；关窗路径 **0 次**（第 4 步）。若以管理员身份启动，这些次数全部变成 0 次，第 2 步的提权重启与第 3 步的换源实验随之作废。
2. 镜像：一份零售 ISO（`sources\install.wim` 与 `sources\boot.wim` 都在），另一份任意 ISO 用于换源。今天机器上没有 `E:\iso`；现成可用的是 `A:\tmp\banape-build-run4\_Factory_\BOOTPE.iso`（529 MB，构建输出，PE 结构，通常没有 `install.wim`），它只够验证挂载、盘符、换源、关窗，不够验证第 1 步的 Ready。
3. 观测命令，都只读、不需要提权：
   - `Get-DiskImage -ImagePath '<iso>' | Select-Object Attached, Size` — 映像还挂着没有（`app/src/iso.rs:52`）。
   - `Get-Volume | Select-Object DriveLetter, FileSystemLabel` — 盘符释放没有。
4. 除第 2 步的提权重启外，同一窗口内各步不重启进程；跨重启的记录另起一行，并写明「重启后」。

## 1. 挂载一个 .iso

- 前提：普通用户启动，选源对话框里给一个 `.iso` 文件（对话框同时接受文件和目录，`app/src/app.rs:974–981`）。
- 看什么：UAC 弹几次；盘符几秒内出现；第 1 步卡片上的 `install.wim` 字节数与 boot 镜像数。
- 算通过：本步 UAC **恰 1 次**（`app/src/iso.rs:188` 一次 `Elevation::Prompt`，经 `iso.rs:90` 的 `Start-Process -Verb RunAs`；这是完整构建会话 2 次 UAC 中的第 1 次，第 2 次在第 2 步）；盘符在 **≤ 10 s** 出现（代码上限：子进程 40×150 ms 轮询 + 根目录 40×100 ms，`iso.rs:180–185`、`219–224`）；卡片为 Found，`install.wim` 字节数 > 0、boot 镜像数 ≥ 1（`app.rs:85–92`）。
- 不算通过的三种样子：又选同一个文件且盘符已经可读时 UAC 仍是 0 次 —— **这是预期，不是缺陷**（`iso.rs:173–211` 整段被跳过，`app.rs:1031` 也不重复卸载）；提示 `Windows attached the image but reported no drive letter`（`iso.rs:213`）；提示 `Windows attached the image at X: but the volume did not open`（`iso.rs:225–227`）。后两条说明挂上了但文件系统没起来，记 FAIL 并抄下盘符。
- 失败会怎样：卡片停在缺少文件的错误态（`app.rs:102–113` 的四种缺件），或引擎在第 2 步返回 `boot.wim not found`（`core/src/engine/builder.rs:263`），`install.wim` 侧要等第 4 步才暴露（`builder.rs:383`）。

## 2. 开始构建（自我提权重启）

- 前提：第 1 步 PASS，仍在普通用户启动的原窗口里；源、目标、组件已配好，停在第 3 页（页眉「03」）且主按钮是「开始构建」。
- 看什么：点「开始构建」后 UAC 弹几次；原窗口是否关闭；是否出现新的 `banape.exe` 进程（提权 token，任务管理器「详细信息」的「已提升」列为「是」）；提权副本窗口落在哪一页、是否自动开始构建；提权窗口日志头一条是什么。确认停在第 3 页且没有自动开跑后，再点一次「开始构建」，看是否直接开始、还弹不弹 UAC。
- 算通过：本步 UAC **恰 1 次**（`build_gate` 在非管理员且未处于重启中时返回 `Relaunch`，调 `relaunch_for_build`，`elevation.rs` 只发一次 `ShellExecuteW(..., "runas", ...)`；这是完整构建会话 2 次 UAC 中的第 2 次，第 1 次在第 1 步挂载 ISO）；原窗口关闭（`relaunch_for_build` 的 `cx.quit()`）；出现提权副本窗口并直接落在构建页（页眉「04 构建」，`resume_build` 设 `self.step = 3`）、**不自动开始构建**（不再调用 `start_build`，主按钮为「开始构建」）；提权窗口日志首行是 `log.adminResumeDetails`，zh-CN 文案含三个值：「已以管理员身份重新启动：向导状态已恢复。源：{source}；输出：{output}；启动索引：{boot}。请确认后点「开始构建」。」，三值与重启前一致。再点一次「开始构建」后直接进入构建（已提权，不弹 UAC），日志切换到 `=== BanaPE 构建已开始 ===` 之后的构建日志。
- **文案与键来源**：`log.adminResumeDetails` 已加入五语（应用 `app/assets/i18n` 与设计源 `gpui/assets/i18n` 副本一致）；`log.adminResumed` 已从五语删除，本流程不再写该键，避免与「不自动开跑」矛盾。
- 不算通过：UAC 0 次（进程已是管理员，前提错）或 2 次及以上；原窗口没关；没出现新进程或新窗口；提权窗口停在别的页、**自动开始构建**、或日志首行没有源/输出/boot 索引三个值；再点「开始构建」又弹一次 UAC。
- 失败会怎样：点「否」或启动失败走第 8.1、8.2 节；提权副本恢复完发现构建条件不成立时，停在源页（`self.step = 0`）并记 `log.wimFailed`，不开始构建。
- 合计：**一次完整构建会话 2 次 UAC**（第 1 步挂载 1 次 + 本步提权重启 1 次）；不构建直接关窗是 **0 次**（第 4 步）。点「开始构建」到 UAC 弹出之间，原窗口日志先记一条 `log.adminRequired`（`relaunch_for_build`）；UAC 未处理完时再点一次主按钮不会再发一次提权（`relaunch_pending` 为真时 `build_gate` 返回 `Ignore`，`elevation.rs`）。

## 3. 换源（实验记录：非提权能不能卸载提权挂载）

这条单独算实验，结论直接决定警示条能不能降级；按「通过 / 回退」二选一记，不要只写 PASS。

- 前提：第 1 步 PASS，同一窗口不重启，另选一份 `.iso`。
- 看什么：UAC 次数；`Get-Volume` 里旧盘符是否消失；`Get-DiskImage` 的 `Attached`；换过之后第 1 步卡片是否正常。
- 警示条子项：`wizard.sourceDetachPending` 已落地五语（`app/assets/i18n/*.json`，键在 `wizard` 段）。机理是：静默卸载被拒时 `record_detach` 把 `detach_pending` 置真，第 1 步显示这条警示；下一次卸载成功才清掉。所以「警示条出现」本身是**回退的证据**，不是缺陷——没有它反倒说明失败被吞了。触发方式：另选图像让 `Dismount-DiskImage` 被拒（`iso.rs:244–249` 打 `[iso] detach refused, image left attached: <iso> (<reason>)`，同一时刻卡片上出现该条），记 FAIL 并抄下原因行，不要记 PASS。
- 通过（可降级）：UAC **0 次**（`app.rs:1095–1109` 走 `Elevation::Silent`，切换不等结果）；旧盘符从 `Get-Volume` 消失；`Attached=False`。
- 回退（警示条必须保留并补齐五语键）：`Attached=True` 或旧盘符还在；或 stderr 出现 `[iso] detach refused, image left attached: <iso> (<reason>)`（`iso.rs:244–249`）。
- 失败会怎样：静默卸载从不重试、也不提权（`iso.rs:232–236`），所以「失败」的表现不是弹窗，而是**旧盘符还挂着**。把它记成回退，不要记成 PASS。
- 这条不能用 WIM 残留替代实测：ISO 走 `Mount-DiskImage` / `Dismount-DiskImage` 挂出盘符，WIM 走 `dism /Mount-Wim` 挂到目录，两者机制不同，`Get-DiskImage` 对 WIM 架构上就不适用（`A:\tmp\banape-build-comp` 那份 WIM 残留实测报「没有为该文件找到虚拟磁盘支持提供程序」）。要答这条，必须真挂一次 ISO。

## 4. 关窗

- 前提：第 1 步 PASS，不换源，直接点窗口关闭。
- 看什么：UAC 次数；`Get-Process banape` 是否消失；`Get-DiskImage` 的 `Attached`。
- 算通过：UAC **0 次**，进程退出，`Attached=False`。窗口可能晚关约 1 s：`Drop` 在 UI 线程同步跑一次 `Dismount-DiskImage`（`app.rs:1463–1467`）。
- 失败会怎样：被拒时只有 stderr 一行（`iso.rs:245–248`），界面上没有任何提示，镜像留在盘上；与第 3 步合并判定，两项都 Attached=True 就是「非提权卸载提权挂载不可行」。

## 5. 崩溃（结束进程）

- 前提：第 1 步 PASS，镜像还挂着。
- 看什么：任务管理器结束 `banape.exe`，再查 `Get-DiskImage` 与 `Get-Volume`。
- 算通过：`Attached=True` 是**预期行为**，不是缺陷 —— `Drop` 没有机会跑（`app.rs:1459–1467`）。
- 怎么清：提权 PowerShell 里 `Dismount-DiskImage -ImagePath '<iso>'`（与 `iso.rs:159–164` 同一条命令）。清不掉就抄下 `Get-DiskImage`、`Get-Volume` 两份输出交维护者，重启前不要反复试。

## 6. 构建中拔盘

- 前提：零售 ISO、第 1 步 Ready，开始构建，进度进入第 5 步（应用补丁，权重 60）或第 4 步（加载注册表）中段时拔掉介质。
- 看什么：停在哪一步、日志最后几行、界面是否还在画。
- 算通过：日志出现 `[FAILED] <步骤名>: <系统错误>`（`builder.rs:203–213`），进度停在该步，不出现构建完成；并且退机动作跑过 —— 日志里有 `构建未完成，正在卸载 WIM 映像并放弃更改...` 与 `已卸载 WIM 映像（更改已放弃）`，或 `撤销 SUBST 失败，映射仍存在`（`core/src/engine/handback.rs:47`）、`卸载 WIM 映像失败，挂载点仍被占用`（`:59`）这两条 warn 之一。顺序固定为 hive → 盘符 → 映像，`hand_back` 在 `handback.rs:36–62`。
- 不算通过的三种样子：拔盘后 **2 分钟**内没有新日志（`ToolRunner::run` 等子进程退出、无超时，`tool_runner.rs:98–155`）；出现构建完成的假成功；`_Factory_\target\mounted` 留下无主的挂载而日志里没有卸载记录。

## 7. 构建失败路径的提权卸载（逻辑已验证、真机未跑）

这条是新增的抹除动作：构建失败/中止时若 WIM 仍挂载，引擎请求**一次**提权跑 `dism /Unmount-Wim /Discard`。关窗路径不请求提权，这条不变（第 4 步量的仍是 0 次）。

- 实现位置：`core/src/engine/wim_manager.rs:141–169` 的 `discard_after_failure`（未挂载直接返回；已提权走 `admin: true` 直接路径，`:150–158`；未提权走 `run_once_elevated`，`:160`），`tool_runner.rs:165–196` 的 `run_once_elevated`（一次尝试）、`tool_runner.rs:294–307` 的 `elevate_launch`（生成 `Start-Process -Verb RunAs -PassThru -Wait -WindowStyle Hidden` 与 `exit $p.ExitCode`）、`handback.rs:89–93` 的 `discard_mount`。

- 前提：零售 ISO，普通用户启动并已按第 2 步进入提权副本，构建进入第 4 步（加载注册表）之后 WIM 已挂载，再让这一步失败（拔盘，或提取阶段报错中止）。
- 看什么：失败那一刻有没有再弹 UAC；日志里有没有 `构建未完成，正在卸载 WIM 映像并放弃更改...` 与 `已卸载 WIM 映像（更改已放弃）`（`handback.rs:54`、`:56`）；进程是不是以原来那条 `[FAILED] <步骤名>: <message>` 退出、没有被这次卸载拖延；提权窗口关掉之后 `dism /Get-MountedWimInfo`（提权窗口里跑）是否已无该挂载点。
- 算通过：失败时**补弹 UAC 0 次**（提权副本里 `is_elevated()` 为真，`discard_after_failure` 走 `admin: true` 直接路径，不再发 `Start-Process -Verb RunAs`；整条构建会话仍是第 1、2 步那 **2 次** UAC）；日志两条都在且只出现一次；退出码与失败原因仍是原构建错误（卸载失败不阻断，`handback.rs:54–60`）；挂载表里没有残留。
- 不算通过的三种样子：失败时又弹 1 次或更多 UAC（已提权还再提权，或未提权分支在重试）；日志出现 `卸载 WIM 映像失败，挂载点仍被占用: <reason>` 之后进程卡住不退出（拒绝只该记一行、不重试、不阻断）；失败之后挂载表里仍有该目录而日志没有任何 `[FAILED]`/warn 记录。
- 失败会怎样：与第 6 步同一条退机链（hive → 盘符 → 映像），只是映像这一步多一次提权；被拒时留挂载、只留一行 warn，用户看到的仍是原来那次构建失败。
- 离线单测 `the_failure_path_asks_for_one_elevation` 覆盖的是**未提权进程**这一支：`run_once_elevated` 只发一次 `Start-Process -Verb RunAs`、不重试；走 app 全流程时构建进程已是提权副本，不经过这一支。

**已验证的部分（离线桩，不需管理员）**：`cargo test --locked --lib` → 35 passed / 0 failed，exit 0（`CARGO_TARGET_DIR=A:\tmp\banape-core-target`，2027-01-01）。相关四条：
- `tool_runner::tests::the_failure_path_asks_for_one_elevation` —— 未提权路径的启动行里 `-Verb RunAs` 恰好一次，`/Unmount-Wim`、`/MountDir:<dir>`、`/Discard` 三个参数逐字在，`exit $p.ExitCode` 在。
- `handback::tests::a_refused_discard_is_logged_once_and_does_not_block_the_failure` —— 拒绝时 warn 恰好一条、带原因、不重试，`hand_back` 正常返回。
- `handback::tests::a_failed_build_hands_back_the_hives_then_the_drive_then_the_image`、`the_hand_back_keeps_going_when_a_step_fails` —— 三步顺序与「首步失败后两步仍执行」。
`cargo fmt --check` exit 0，`cargo clippy --locked --all-targets` exit 0。

**真机未跑的原因**：这一条要在**同一进程里**先挂上 WIM 再失败，前提是一份零售 ISO（`sources\install.wim` 与 `sources\boot.wim` 都在）加一次真实构建；本机没有 `E:\iso`，`A:\tmp\banape-build-run4\_Factory_\BOOTPE.iso` 是 PE 结构，走不到第 4 步的挂载。所以这条记 **逻辑已验证、真机未跑**，不记 PASS。

**已知边界**：这条只覆盖本进程的失败。进程被杀之后新起的进程 `mount_state.mounted` 是 `false`（状态只在内存里），第 4 步那种崩溃残留它捡不回来，仍按「预期留挂载、提权手工清」处理。

## 8. 提权重启四态验收

适用：普通用户启动，按下面四个状态各跑一遍并各记一行 `PASS / FAIL / SKIP`；无法在真机构造条件时按开头口径记 SKIP 并写原因，**SKIP 不算通过，不记 PASS**。四态与下文小节的对应：① 拒绝 UAC = 8.1；② 接受后恢复成功 = 8.4；③ 接受后恢复时源不在了 = 8.5；④ 接受后被外部改动 resume 文件 = 8.6。8.2、8.3 是 UAC 弹出前写 resume / 启动失败的两个附加分支，单记，不计入四态。

**安全边界（本项目自定义）**：`%LOCALAPPDATA%\BanaPE\resume-build.json` 对同用户任意进程可写。`take_resume` 先 rename 到唯一名再读取、读完即删，只缩小检查与使用之间的竞态；不做 HMAC，resume 文件不是密码学边界，对同用户攻击者无效。恢复成功后提权副本停在第 3 页等人确认，不自动开始构建。

### 8.1 态①：被拒（UAC 点「否」，`adminDeclined`）

- 前提：普通用户、第 1 步 PASS，第 3 页源、目标、组件都齐全，主按钮为「开始构建」。
- 看什么：点「开始构建」→ UAC 弹 1 次，点「否」；原窗口是否还在、位置是否不变；日志新增哪几行；是否自动再弹 UAC。
- 算通过：原窗口还在且位置不变（`relaunch_elevated` 返回 `Err` 走 `app.rs:707–714`，没有 `cx.quit()`）；日志依次是 Info `log.adminRequired` 与 Error `log.adminDeclined`（zh-CN：「无法以管理员身份重新启动 BanaPE：{error}。本次没有开始构建。」），其中 `{error}` 为 `ShellExecuteW(runas) failed with code 1223`（`elevation.rs:215–222`，代码 1223 = 用户拒绝）；**不自动重试**——该分支没有循环或重试代码，`relaunch_pending` 已复位（`app.rs:708`），要再试只能再点一次主按钮；没有提权副本、没有构建开始。
- 不算通过：原窗口关闭；构建开始；自动连续弹第二次 UAC；日志没有 Error 行或 `{error}` 不是 code 1223。
- 失败会怎样：若被拒后原窗口关闭或开始构建，说明拒绝被当成成功，会在用户没同意时留下提权进程；记 FAIL 并抄日志两行。拒绝后 `%LOCALAPPDATA%\BanaPE\resume-build.json` 已写好并留在盘上（`app.rs:696` 先写文件再弹 UAC）：它只在带 `--resume-build` 的启动里被读取并删除（`take_resume`），普通启动不读；下次点「开始构建」会覆盖它。

### 8.2 附加分支：启动失败（`relaunch_elevated` 返回 `Err`，非 1223）

- 前提：同 8.1；让 `ShellExecuteW(runas)` 返回一个 ≤32 且不是 1223 的失败码（例：安全策略拦截或系统拒绝启动；验收机能否构造视环境而定）。
- 看什么：同 8.1，另抄下日志 Error 行里 `{error}` 的 code。
- 算通过：原窗口还在且位置不变、不自动重试；日志同样是 Info `log.adminRequired` + Error `log.adminDeclined` 同一句模板，与 8.1 的区别只在 `{error}` 为 `ShellExecuteW(runas) failed with code <非 1223>`（`elevation.rs:221`、`app.rs:709–711`；当前没有单独的「启动失败」文案键）。
- 不算通过：窗口关闭或构建开始；日志不是 Error；自动重试；`{error}` 写的还是 1223（说明没有真的构造出非 1223 的失败）。
- 失败会怎样：同 8.1，应 FAIL；日志缺少原因则用户无从判断是拒绝还是启动失败。若验收机构造不出非 1223 的失败，记 SKIP 并写原因。

### 8.3 附加分支：resume 文件写不出

实现分两支，日志文本不同，实测按实际命中的那支记：

- 前提（按要测的分支选一）：**A** `%LOCALAPPDATA%` 缺失，`resume_path()` 返回 `None`（`elevation.rs:148–151`）；**B** `%LOCALAPPDATA%\BanaPE` 或其中的 `resume-build.json` 被做成不可写（手工改目录权限，或用同名只读占位文件），使 `write_resume` 失败（`elevation.rs:153–160`）。两种都从普通用户窗口点「开始构建」。
- 看什么：UAC 是否弹出；原窗口是否还在；日志里的 Error 原文；有无提权副本或构建开始。
- 算通过：**A** 日志出现 Info `log.adminUnavailable`（zh-CN：「找不到存放恢复文件的用户目录，BanaPE 没有重新启动。请改用管理员身份运行。」），无 UAC、不关窗（`app.rs:689–695`）；**B** 日志出现 `write_resume` 原始错误的 Error 行——`could not create <目录>: <系统错误>` 或 `could not write <路径>: <系统错误>`（`elevation.rs:155–159`），无 UAC、不关窗、不尝试提权（`app.rs:696–700`）。两支都应是原窗口保留、位置不变、没有构建开始。
- **与需求说明的差异**：`log.adminUnavailable` 只在 A（`LOCALAPPDATA` 缺失）时打；「把 resume 目录做成不可写」命中 B，打的是未本地化的 `write_resume` 错误串，**不是** `log.adminUnavailable`。本单按实现分两支写。
- 不算通过：弹出 UAC 或原窗口关闭；日志不是对应分支的 Error 文本（例如 B 打出 `adminUnavailable`，或 B 没有任何日志）；构建开始。
- 失败会怎样：写不出 resume 仍继续提权，提权副本读不到文件、恢复不了向导；或出错直接关窗，用户看不到原因。测完把权限改回、删掉占位文件。

### 8.4 态②：恢复成功（六项逐项核对）

- 前提：普通用户、第 1 步 PASS；构建前在第 3 页记下六项原值：①界面语言（locale）②输出模式（iso/usb）③输出路径 ④boot 索引 ⑤ADK 路径 ⑥组件开关。点「开始构建」并在 UAC 点「是」。
- 看什么：提权窗口界面的语言；是否停在第 3 页等待确认（不自动开始）；日志首行 `log.adminResumeDetails` 的源、输出、启动索引三个值；再点「开始构建」后的日志与引擎挂载 WIM 那行；构建完成后设置页的 ADK 路径；组件页的开关状态；原窗口是否已关。
- 算通过（六项逐项，**任一项不一致即判 FAIL**）：
  1. **界面语言**：提权窗口界面语种 = 原 locale（`resume_build` 在恢复 locale 的同时把 `locale_follow_system` 置假，重启后不跟随系统语言）。
  2. **输出模式**与 3. **输出路径**：恢复后日志首行 `log.adminResumeDetails` 里的 `output` = 原输出路径，`output_mode` 恢复为原模式；再点「开始构建」后日志「目标：<原路径> (<原模式>)」（`log.targetInfo`）两字段也与原值一致。
  4. **boot 索引**：恢复后日志首行 `log.adminResumeDetails` 里的 `boot` = 原 boot 索引；再点「开始构建」后引擎日志第 2 步「挂载 WIM: … [<index>] -> …」（`core/src/engine/builder.rs:303–309`）方括号里的数字一致。
  5. **ADK 路径**：构建完成后打开设置页，「ADK 路径」显示 = 原值（恢复时 `resume_build` 直接赋值）。
  6. **组件开关**：再点「开始构建」后日志「已选 N 个组件」（`log.componentInfo`）的 N = 构建前记录的启用数；构建完成后组件页各开关也与记录逐项一致（恢复按 id 匹配）。
  另：恢复后日志首行 `log.adminResumeDetails` 里的 `source` = 原来源；提权窗口应落在构建页（页眉「04」）并**停住等待确认**（主按钮仍为「开始构建」，进度不动）；确认后点「开始构建」才进入构建，已提权不再弹 UAC。
- 不算通过：以上六项任意一项与原值不同（分别记：语言不一致 FAIL、输出模式不一致 FAIL、输出路径不一致 FAIL、boot 索引不一致 FAIL、ADK 路径不一致 FAIL、组件启用数或开关集合不一致 FAIL）；没落在构建页或**自动开始构建**；恢复日志首行缺少源/输出/boot 索引三个值；源目录已不存在或源镜像恢复失败时停在源页（`self.step = 0`）并记 `log.wimFailed`，这不算恢复成功——这种情况按 8.5 记；若验收时源仍完好却走到这条路，在 8.4 记 FAIL。
- 失败会怎样：提权副本用错语言、错目标或漏掉组件继续构建，产物与用户在普通窗口里选的不一致而日志不显眼；记 FAIL，抄下日志开头 5 行、六项原值与实际值。
- **重启后不恢复旧向导**：构建结束后关掉提权窗口，以普通用户直接重启 `banape.exe`（不带任何参数）→ 首帧必须是第 1 页（源页，默认 `step = 0`），不能带出刚才的源、步骤或配置。依据：恢复时 `take_resume` 已把 `resume-build.json` rename 成唯一名、读完并删除（`elevation.rs` 的 `take_resume`），普通启动 `resume_from_args` 找不到 `--resume-build` 返回 `None`，`with_resume` 只在 `Some` 时调用 `resume_build`；盘上也不应再有任何 `resume-build.json` 或 `resume-build.claimed-*` 文件（若从 8.1/8.2 残留的旧文件还在，普通启动同样不读，但应记下它仍在）。重启后直接进入构建页或带出旧源 → 记 FAIL 并抄下当时的页眉与源路径。

### 8.5 态③：接受 UAC 后源不在了

- 前提：普通用户启动，第 1 页选好源并进到第 3 页（页眉「03」），主按钮为「开始构建」；记下原源路径（文件夹源）或挂载盘符根（镜像源）。点「开始构建」让 UAC 弹出但先不点「是」；在 UAC 弹窗还开着时从外部移走源：文件夹源改名或移到别处，镜像源先在提权 PowerShell 里执行 `Dismount-DiskImage -ImagePath '<iso>'` 卸掉原盘符。然后在 UAC 点「是」。
- 看什么：提权副本落在哪一页（页眉「01」还是「04」）；第 1 页源卡片显示哪条缺件文案；日志最后几行；有没有自动开始构建；`%LOCALAPPDATA%\BanaPE\` 下还有没有 resume 文件。
- 算通过：提权副本**停在第 1 页（源页）**（`resume_build` 发现 `!self.can_build()` 后设 `self.step = 0`，`app/src/app.rs:908–915`），不停在第 3 页（页眉「04」）；源卡片为缺件错误态，文案对应实际原因：源文件夹已不存在时为 `wizard.sourceMissingFolder`（zh-CN：「这个文件夹打不开，检查一下磁盘还在不在。」），文件夹还在但缺文件时为 `wizard.sourceMissing` / `wizard.sourceMissingBoot` / `wizard.sourceMissingBoth`（`app.rs:123–129, 306–333, 1388–1397`）；日志依次出现 Error `log.wimFailed: <具体缺件文案>`（`finish_source_pick` 探测失败记下，`app.rs:1342–1351`）、Info `log.adminResumeDetails`（源/输出/boot 三值）、Error `log.wimFailed`（退回源页后再记一条，`app.rs:913–914`）；**不自动开始构建**，也没有可用的构建动作；`%LOCALAPPDATA%\BanaPE\resume-build.json` 与 `resume-build.claimed-*` 都不残留（`take_resume` 读完即删，`app/src/elevation.rs:172–185`）。
- 不算通过：提权副本停在第 3 页（页眉「04」）而源已不存在、主按钮空转或仍能点出构建；自动开始构建；源卡片没有缺件提示或日志没有 `log.wimFailed`；盘上仍留着 `resume-build.json` 或 `resume-build.claimed-*`。
- 失败会怎样：若停在第 3 步空转，用户看不到源已失效，点「开始构建」也只会得到无解释的失败；若仍继续构建，引擎要到复制 `boot.wim` 时才发现源缺失并报 `boot.wim not found`（`core/src/engine/builder.rs:355`），或者拿着已消失的源路径卡住。两种情况都记 FAIL，抄下页眉、源卡片文案和日志最后 5 行。

### 8.6 态④：接受 UAC 后 resume 文件被外部改动（应拒、不执行）

- 前提：普通用户启动，第 1 页选好源并进到第 3 页，主按钮为「开始构建」。点「开始构建」让 UAC 弹出但先不点「是」；记下 `%LOCALAPPDATA%\BanaPE\resume-build.json` 原内容后，在提权副本读取它之前从外部改掉它（手工验收在点「是」前改好；提权副本启动后才读取该文件，效果等同于接受后被改）。在以下两种会被拒的改法中选一种：
  - A：把文件覆盖成非 JSON 文本，例如 `not json`。
  - B：写成合法 JSON 但去掉 `srcFolder`（或把 `srcFolder` 写成空串），例如 `{"outputPath":"D:"}`。
  改完再在 UAC 点「是」。
- 看什么：提权副本有没有 Error 日志、原文是什么；停在哪个页面（页眉「01」还是「04」）；源、输出、boot 是否被加载；有没有自动或可开始的构建；盘上还有没有 `resume-build.json` 或 `.claimed-*`。
- 算通过：`take_resume` 认领并读取被改的文件后，`Resume::from_json` 拒收（`elevation.rs:107–120, 172–185`）；`resume_build` 只把错误原文写入日志（Error）并返回，不改任何向导状态（`app.rs:864–870`）；提权副本停在**第 1 页（源页，`step = 0`）**，不进入第 3 页、不恢复源/输出/boot、不开始也不允许开始构建；日志 Error 原文为 `resume file is not JSON: <解析错误>` 或 `resume file names no source folder`；盘上 `resume-build.json` 与 `resume-build.claimed-*` 均不残留（`elevation.rs:183` 读完即删）。
- 不算通过：提权副本进入第 3 页并展示被改动的源/输出/boot；自动开始构建；日志没有 Error 或错误被吞掉；盘上仍残留 `resume-build.json` 或 `resume-build.claimed-*`。
- 失败会怎样：若篡改后的文件被当成正常状态恢复，提权副本会把外部写入的源/输出/boot 带进构建页，用户确认后可能按被改的目标构建；若停在源页却没有 Error 日志，用户不知道重启为什么没恢复。两种情况都记 FAIL，抄下篡改后的文件内容、页眉与日志。
- **边界**：本项只验收结构被改坏（非法 JSON / 缺非空 `srcFolder`）后被拒。当前实现不做 HMAC、没有校验和（`elevation.rs:11–13`，安全边界见本节开头）：如果把文件改成另一份字段合法且含非空 `srcFolder` 的 resume，不会被拒，会按改动后的内容恢复并停在第 3 页等用户确认；需要验收「任意字段改动都拒」时按 FAIL 记下这个缺口，不要误记 PASS。
