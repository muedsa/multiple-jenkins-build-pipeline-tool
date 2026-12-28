# 多 Jenkins 发布管道工具

一个 Windows 桌面小工具，把「按环境顺序逐个发布同一个服务」这件重复劳动自动化：

1. 在列表里勾选要发布的服务（常用的可以点星标标成常用，下次直接筛出来）；
2. 点「加入队列（N）」，所有服务**并行**开始，各自沿环境链逐级推进；
3. 某个服务在某级环境构建 **成功** 后，自动在下一级触发 **同名 Job**；
4. **每个任务跑完各自弹一次系统通知**，告诉你这个服务的结果，文案可以自己改。

环境级数是**任意**的，想配几级配几级（如 `dev → sit → uat → prod`），数组顺序就是执行顺序。

技术栈：Rust + [GPUI](https://github.com/zed-industries/gpui)（通过 `gpui-kit` 引入 GPUI 及 `gpui-component` 输入控件）。
整个程序是单个原生可执行文件，**不依赖 WebView2、Node.js 或前端框架**；在 Windows 上走 Direct3D 11 渲染、DirectWrite 文本渲染。
项目结构是一个 Cargo 工作区：`crates/core` 是与界面无关的核心逻辑，`crates/app` 是 GPUI 桌面界面。只调 Jenkins 标准 REST API，
实测对象是 **2.528.x**。代码里没有按 Jenkins 版本分支的逻辑，但其它版本未经实测。

---

## 快速开始

```bash
cargo run -p jenkins-pipeline-app              # 开发运行（带控制台窗口，方便看日志）
cargo test --workspace                         # 跑核心与界面层的测试
cargo build --release -p jenkins-pipeline-app  # 构建 release，产物在 target/release/jenkins-pipeline-tool.exe
```

要求：Windows 10 / 11 x64，Rust 工具链（`x86_64-pc-windows-msvc`，需要 VS 的 C++ 链接器）。
release 构建默认不显示控制台窗口，托盘建不起来等非致命错误会写到 stderr（在终端启动 release exe 时可见）。

> 单实例互斥见「托盘、窗口与单实例」：`cargo run` 起的那份和你已构建的副本算同一个程序，后启动的会被直接拦掉。

---

## 优化报告：从 Tauri + React 到 GPUI

> 结论先说：**启动到可交互约快 43%，常驻私有内存降到旧版约 29%，进程从 7 个减到 1 个；但单文件 exe 体积约为旧版 2.1 倍，空闲 CPU 略高（约 1.4% vs 0.16% 单核）。发布任务本身的执行速度没有变化（两版共用同一份核心代码）。**

### 测试环境与口径

- **环境**：2026-12-28，Windows 10 企业版 22H2（19045，x64），Intel Core i5-10500（6 核 12 线程），23.7 GB 内存，Intel UHD Graphics 630；WebView2 Runtime 159.0.4402.78；rustc 1.101.0；GPUI 0.3.0（gpui-kit 1.1.0）。
- **旧版**：`main` 分支 `26155e5`，用 `pnpm tauri build --no-bundle` 构建的 release exe（Tauri 2.12 / React 19 / Vite 8）。
- **新版**：`gpui-refactor` 分支当前代码，用 `cargo build --release -p jenkins-pipeline-app` 构建。
- **数据**：同一份合成配置：4 个环境（dev / sit / uat / prod）、60 个服务（12 个常用、8 个各带 2 个构建参数）、默认通知文案；**只读启动，不触发任何保存**。
- **启动**：每次启动新进程，先热身 1 次，再正式跑 5 次取中位数。计时从 `Process.Start` 开始，每 20ms 用 Windows UIAutomation 轮询主窗口下是否出现「搜索服务名…」输入框（能操作即算就绪），同时记录主窗口句柄首次出现的时间。测的是**热启动**（系统文件缓存已热，未测重启后的冷启动）。
- **内存 / 线程**：就绪后静置 6 秒，查询 `Win32_PerfFormattedData_PerfProc_Process`，按父进程链汇总整个进程树（旧版的 6 个 msedgewebview2 子进程都算进去）。「私有工作集」最接近任务管理器里看到的私有内存；「工作集合计」会把 WebView2 子进程之间共享的 DLL 页重复计入，只适合看趋势。
- **空闲 CPU**：静置后连续 10 秒采样进程树的 `TotalProcessorTime` 增量，换算成**占单个核心的百分比**（不是整机百分比）。

### 实测结果（5 轮中位数）

| 指标 | 旧版 Tauri + React | 新版 GPUI | 变化 |
| --- | --- | --- | --- |
| 启动到「搜索服务名…」可交互 | 911.8 ms（846.4–942.9） | 517.0 ms（486.9–561.0） | **−394.8 ms（−43.3%）**，约 1.76× 更快 |
| 主窗口首次出现 | 153.1 ms | 435.7 ms | +282.6 ms（旧版先出原生窗口，再等 WebView 内容） |
| 常驻进程数 | 7（主进程 + 6 个 `msedgewebview2` 子进程） | 1 | −6 |
| 线程数（进程树合计） | 169 | 28 | −141（−83.4%） |
| 私有工作集（Working Set - Private） | 93.2 MB（93.1–95.8） | 27.1 MB（26.9–27.2） | **−66.1 MB（−70.9%）**，约为旧版 29% |
| 提交内存（Private Bytes） | 139.5 MB | 33.3 MB | −106.2 MB（−76.1%） |
| 工作集合计（Working Set） | 376.7 MB | 64.0 MB | −312.7 MB（−83.0%，合计值含共享页重复计数） |
| 空闲 CPU（10 秒均值，占单核） | 0.16%（0.00%–0.47%） | 1.41%（0.94%–1.72%） | +1.25 个百分点（**新版更高**） |
| 可执行文件大小 | 7,630,336 B（约 7.28 MiB） | 16,245,248 B（约 15.49 MiB） | +8,614,912 B（约 2.13×） |
| 运行前提 | 需系统安装 WebView2 Runtime | 无额外运行时（Direct3D 11 + DirectWrite） | — |

### 怎么解读

- **启动更快，但快在「可交互」而不是「窗口出现」。** 旧版原生窗口约 0.15s 就出现，之后 WebView2 初始化、加载前端 bundle、React 首次渲染，直到约 0.91s 输入框才可用；新版约 0.44s 出现窗口时已经画好完整界面，约 0.52s 即可交互，不会先给一个空白或加载中的窗口。按「到可交互」算，新版快了约 0.39s（约 1.76×）。
- **内存收益最大。** 常驻私有工作集从 93.2 MB 降到 27.1 MB（减少 70.9%，约为原来的 29%），提交内存从 139.5 MB 降到 33.3 MB；常驻进程从 7 个降到 1 个，线程从 169 降到 28。这是去掉 Chromium/WebView2 与 React 运行时后的直接结果。
- **exe 体积变大。** 新版把渲染与文本栈（GPUI、Direct3D 11 / DirectWrite 相关依赖）编进单个可执行文件，约 15.49 MiB，是旧版 7.28 MiB 的约 2.13 倍；旧版则把大头放在系统共享的 WebView2 Runtime 里（本机该版本目录约 1.1 GB，但由多个应用共享，不应全算在旧版头上）。新版换来的是无需 WebView2、单文件即可运行的部署方式。
- **空闲 CPU 是新版唯一明显退步的指标。** 窗口显示、无任何操作时，新版 10 秒平均占用单核约 1.41%（5 轮 0.94%–1.72%），旧版约 0.16%（0.00%–0.47%）。绝对差约 1.25 个百分点，电量敏感场景下值得留意；具体原因本轮未定位（可能与 GPUI 可见窗口的帧调度 / 重绘有关），留作后续优化项。
- **发布速度不变。** 两版的 Jenkins 触发、排队、轮询、阶段提前放行、超时与重试逻辑来自同一份核心代码（原本的 Rust 后端抽到 `crates/core`，算法未改），轮询频率由环境配置决定。因此一次发布要等多久仍取决于 Jenkins 构建本身；本轮没有发现、也不应预期「发布更快」的收益，收益在启动、常驻内存和界面实现上。
- **没有量化的项目：** 冷启动（清空文件缓存或重启后）、长时间运行或大量并发任务时的内存曲线与 CPU、点击 / 切页 / 滚动等交互延迟、GPU 显存与占用、安装包体积（现在不产出安装器）。这些不包含在上表结论内。

### 如何复现

```bash
# 1. 在临时 worktree 构建旧版（main 分支）
git worktree add ../jbt-tauri-bench main
cd ../jbt-tauri-bench
pnpm install --frozen-lockfile
pnpm tauri build --no-bundle
# 旧版产物：src-tauri/target/release/multiple-jenkins-build-pipeline-tool.exe

# 2. 回到主仓库构建新版
cargo build --release -p jenkins-pipeline-app
# 新版产物：target/release/jenkins-pipeline-tool.exe
```

把测试机的 `%APPDATA%\com.muedsa.multiple-jenkins-build-pipeline-tool\config.json` 临时备份并替换为上述 4 环境 / 60 服务的合成配置（JSON 字段见「开发」与配置相关说明），用同一套测量脚本分别启动两个 exe 各 6 次（1 次热身 + 5 次记录），测完还原原配置即可。测量脚本是本轮的一次性工具，未收入仓库；判定就绪与内存 / CPU 的采集口径见上面的「测试环境与口径」。

---

## 界面长什么样

单窗口、两个页签，都集中在 GPUI 根视图 `AppView` 里，切换只是改一个页签状态：

| 页签 | 内容 |
| --- | --- |
| **发布** | 左侧「选择服务」+「加入队列」按钮；右侧「发布队列」卡片板 + 「日志」面板 |
| **设置** | 「流水线环境」「完成通知文案」「使用说明」三个面板 |

- 标题栏副标题显示当前环境链（如 `dev → sit → uat → prod`），还没配时显示「还没配置流水线环境」。
- 缺配置时，发布页顶部会列出具体缺什么（地址 / 用户名 / API Token）并给一个「去设置」快捷按钮；
  设置页签上有个琥珀色圆点提示「还有配置未完成」。
- 窗口默认 1220×820，最小 900×620；窗口窄于 900px 时两栏布局塌成一栏（窗口最小宽度就是 900px，正常使用碰不到）。
- 深色配色写死在 `crates/app/src/theme.rs`，没有主题开关，也没有多语言（文案全是硬编码中文）。
- 队列全部跑完且卡片非空时，窗口底部会出现一条汇总栏（`队列已全部完成` / `队列已完成，N 个任务失败`）。

---

## 首次配置

进 **设置 → 流水线环境**，按发布顺序逐个添加环境。「添加环境」新建的环境默认名是
`stage-1`、`stage-2`…（自动避开重名），默认 5 秒轮询、90 分钟超时、两个勾选项都关。
每条环境**默认折叠**，点标题栏展开编辑。

| 字段（界面上的原文） | 说明 |
| --- | --- |
| 环境名（同时作为凭据名） | 如 `dev` / `sit` / `prod`。它既是显示名也是标识，**还是凭据的键**，见下节 |
| Jenkins 地址 | 例如 `http://jenkins-dev.corp.local:8080`，不要带 `/job/...`，末尾斜杠会被去掉 |
| 用户名 | Jenkins 登录账号 |
| API Token | 在 Jenkins 的 **个人设置 → Security → API Token** 里生成。输入框是密码型，`已保存，留空则不修改` |
| 轮询间隔（秒） | 查队列项和构建状态的频率，默认 **5**；填 0 或非法值会回落到 5 |
| 单次构建超时（分钟） | 默认 **90**；填 0 或非法值会回落到 90。注意它是**两段各自的**超时，见「执行逻辑」 |
| 忽略 TLS 证书校验（仅在内网使用自签名证书时打开） | 打开后同时关闭证书校验和主机名校验 |
| 本级失败后中止整条流水线（不勾选时，后面环境会继续发布） | 默认不勾选 |
| 命中此阶段即算本级成功（忽略后续 stage） | 留空表示按整条构建结果判定，见「执行逻辑」一节 |

- 点上下箭头调整顺序（数组顺序就是执行顺序），点删除图标删除该环境（弹确认框）。
- 点 **保存** 落盘；点 **测试连接** 会异步探测并显示一行结果，成功时把 Jenkins 版本一起写进那句话里，
  顺便核对版本；**清除 Token** 只在已存有 Token 时出现。
- Token 是在保存环境**之前**先写入凭据管理器的（输入框非空即写）。
- 折叠标题上会显示 `已存 Token` / `未存 Token`，开了中止则多一个 `失败即中止` 标签，填了阶段名则多一个 `阶段放行：xxx` 标签。

### Token 存在哪里

**API Token 不会写进配置文件**，而是交给 Windows 凭据管理器（「控制面板 → 凭据管理器 →
Windows 凭据」）。一个环境一条，`用户名` 就是环境名，条目名由 keyring 按「`用户名.服务名`」
拼出，形如 `dev.multiple-jenkins-build-pipeline-tool`。

界面上留空输入框不等于清空 Token —— 只有点 **清除 Token** 或提交空白值才会删。

**给环境改名时，工具会自动把已保存的 Token 挪到新名字下**，正常改名不会丢 Token。
但如果新名字下本来就存过 Token，则保留新名字那一份、不动旧条目（不覆盖）。

### 配置文件

```
%APPDATA%\com.muedsa.multiple-jenkins-build-pipeline-tool\config.json
```

目录和文件名与旧版 Tauri 实现完全一致，升级到 GPUI 版后原有配置可直接沿用。

- 内容是美化过的 JSON，写入走「先写 `config.json.tmp` 再 rename」，避免半截文件。
- **文件缺失或解析不出来时静默回退到默认配置**（`dev` + `test` 两个空环境、空服务清单、默认文案），
  不报错也不备份 —— 那个坏文件会一直留在磁盘上，直到下一次保存覆盖它。
- 老配置会自动迁移：v1 的顶层 `dev` / `test` 两段会被读成两级环境，环境名固定回落为
  `dev` / `test`，**故意保持和凭据键一致**，免得升级后 Token 突然“找不到”。
  迁移只看数据形状，文件里的 `version` 字段读时被忽略，写出时统一置为当前版本（`2`）。
- 保存前会做规范化：去掉空名字和重名环境（保留第一个）、服务名去空格去重。

---

## 添加服务

回到 **发布** 页，服务清单是**本机配置**，不会跟着仓库走。两种方式：

### 从 Jenkins 搜索添加（推荐）

点「**从 Jenkins 搜索**」，工具调**流水线里第一个环境**（服务清单按「各环境同名 Job」
约定维护，列第一个环境就够）拉取全部可构建 Job，在弹窗里勾选、批量添加 ——
不用手输，也就不会把 Job 名写错。

- 列表**只在打开弹窗时拉一次**，之后搜索全是本地过滤（按完整名或末级名，不区分大小写），
  不会每敲一个字就打一次 Jenkins。
- **一次最多显示 200 条**，已添加的排到后面；超出的会提示「输入关键字可继续筛选」。
- 已经在清单里的标 `已添加` 并置灰；带文件夹层级的用灰色小字补出完整路径（`team-a/svc-1`）。
- **文件夹、多分支流水线、View 这类容器不会出现在列表里** —— 它们本身不能直接触发构建，
  工具会递归进容器只收集可构建的 Job（FreeStyle / Pipeline / Maven / Matrix 等）。
- 确认后走的是批量添加接口（已存在的自动跳过），并且**新加的服务会被自动勾上**。

### 手动输入

点「**手动输入**」（再点一次取消），文本框里可以一次粘一批：
换行、半/全角逗号、分号、空格都会被当成分隔符。适合 Jenkins 一时连不上、
或想先按约定把服务名列好的场景。

### 通用说明

- **服务名就是 Jenkins Job 名**，约定各级环境上是同名 Job，只是服务器不同。
  支持文件夹型 Job，用 `/` 分层即可，例如 `team-a/order-service`。
- 如果 Job 需要参数，点行尾的铅笔（编辑）图标打开编辑弹窗加「参数名 / 参数值」。带了参数的服务在列表里
  标一个 `参数 n`，触发时会带上表单值。
- 点星标图标标为常用，之后勾「只看常用」快速筛出来；点删除图标删除（弹确认框）。
- 勾选支持搜索框过滤、`全选当前`（只选筛出来的）和 `清空`；面板标题实时显示 `已选 n / m`。
- 每次入队都会把这次勾选记进配置（`lastSelection`），下次打开自动回填；如果记下的服务后来被删了，
  就退回勾选全部「常用」项。

---

## 发布队列与执行逻辑

一个「服务 × 一条流水线」是一个**独立任务**，任务 id 形如 `task-1`（界面上不显示）：

- **入队即开跑，全部并行**：每个服务一个协程，入队瞬间全部启动，互不等待。
- **任务内部逐级串行**：沿 `dev → sit → uat → prod` 依次推进，上一级成功才进下一级。
- **卡片状态**：`等待` / `排队中` / `执行中` / `成功` / `失败` / `已跳过` / `已取消`。
  每一级单独一行，有自己的状态、构建号 `#42`、耗时和带外链图标的 `日志`（用系统浏览器打开该次构建页面）。
- **某一级失败的默认行为**：只把该级标为失败，**后面的环境继续发布**。
- **勾了「本级失败后中止整条流水线」**：该级失败后，它后面所有级都标 `已跳过`，
  理由写「上一级 X 未成功且设为失败即中止，故跳过本级」。判定用的是**刚跑完那一级**的开关。
- **只有 `SUCCESS` 算成功**：`UNSTABLE`（有测试失败）按失败处理，免得带着问题往下走；
  `ABORTED` 和未知结果也都不算成功。
- **看得到 Job 内部跑到哪一步**：等待期间每轮轮询都会顺带读一次 Jenkins Pipeline 的阶段列表，
  环境行下面列出各阶段（`✓ Checkout`、`● Deploy`、`○ Verify` 这样），阶段一挪动就在日志里记一行。
  阶段名旁边是它自己的耗时。
- **命中即放行（环境上填了 stage 名时）**：该阶段一旦成功，本级直接算 `成功` 并开始下一个环境的
  构建，**不等它后面的阶段跑完** —— 典型用法是 Jenkinsfile 里 `Deploy` 之后还有推送通知、
  清理 workspace 之类不关心成败的收尾阶段。此时：
  - 卡片上会标「按阶段「Deploy」提前放行」，耗时记的是**我们实际等了的时长**，不是 Jenkins 的构建时长；
  - 阶段名匹配不区分大小写、两侧空格会被忽略，只有状态为 `SUCCESS` 才算命中；
  - **Jenkins 上那条构建不会被中断**，它会自己跑完，工具只是不再看它；
  - 填了名字但一直没出现同名阶段（拼错、或那是 FreeStyle Job）时，本级退回按整条构建结果判定，
    并在日志里提醒一次，不会因此卡死或误判失败。
- **单个取消**：卡片右上角的取消（禁止）图标只取消那一个任务，其他任务照常跑，队列不清空。
  **没有「一键取消全部」**。
- **重新入队**：同一个服务可以反复加入队列（每次都是新任务），方便重跑。
- **清理**：队列头部的「清理已结束」（只在有已结束任务时出现）把 `成功/失败/已跳过/已取消`
  移出列表，还在跑的不动。排序规则是执行中/排队 → 等待 → 已结束。
- **整批预检查**：入队前会先把所有环境的客户端建好，所以**任何一个环境没配好（缺地址、
  缺用户名、没存 Token）都会让整批拒绝入队**，并提示「请在「设置」中补全「X」环境信息」，
  而不是跑到那一级才失败。
- **配置在入队那一刻冻结**：环境链、参数、通知文案都拷进任务里，跑到一半改设置不影响已入队的任务。
- **日志**：右侧「日志」面板按增量事件追加，显示时间和内容（事件里还带级别与所属任务 id，
  级别用于着色，任务 id 界面上不显示），可关「自动滚动」。
  日志和队列状态**都只在内存里**，不落盘、没有条数上限，重启程序即清空。

### 通知

**每个任务跑完各自弹一次**（Windows 系统 Toast），文案里带服务名和它自己的结果，不会等整批结束才提醒。
三种结果各有一套标题+内容（`成功` / `失败` / `被取消`），默认值：

| 结果 | 默认标题 | 默认内容 |
| --- | --- | --- |
| 成功 | `✅ {{serviceName}} 发布完成` | `已在 {{stageChain}} 全部发布成功（耗时 {{duration}}）` |
| 失败 | `❌ {{serviceName}} 发布失败` | `卡在 {{failedStage}}：{{status}}（链路 {{stageChain}}，耗时 {{duration}}）` |
| 被取消 | `⊘ {{serviceName}} 已取消` | `任务被手动取消，停在 {{failedStage}}（耗时 {{duration}}）` |

- 「存在失败时使用另一套文案」这个开关**只管失败**那套；被取消的文案始终生效。
- 三套文案（成功、失败、取消）在设置页里都能编辑；取消那套以前隐藏在前端类型之外，GPUI 版补上了编辑入口。
- 标题或内容被清空时，后端会兜底成 `发布全部完成` / `发布存在失败` / `任务已取消`
  加一句「成功 N 个，失败 M 个」，不会弹出空白通知。
- 已结束的任务卡片上有重发图标（环形箭头），可以单独重发它的通知（通知内容会随任务留着）。
- 通知发送失败**不会**影响发布结果，也只是静默（不会弹错误框）。
- Windows 上通过 GPUI 的 `App::show_system_notification` 发 Toast，启动时用 `App::set_app_identity`
  设置了 `com.muedsa.multiple-jenkins-build-pipeline-tool` / `Jenkins 发布管道` 作为应用标识；
  每个任务用独立 tag，避免后一条把前一条覆盖掉。

### 通知文案变量

设置页里可以用这些 `{{占位符}}`（渲染器支持 14 个）：

| 变量 | 含义 |
| --- | --- |
| `{{serviceName}}` | 本次通知对应的服务名（通知按服务发，这条最常用） |
| `{{reachedStage}}` | 实际推进到的最后一级环境 |
| `{{failedStage}}` | 出错或被取消的那一级环境 |
| `{{stageChain}}` | 环境链路，如 `dev → sit → prod` |
| `{{stageCount}}` | 环境个数 |
| `{{status}}` | 本任务结论：`成功` / `失败` / `已取消` |
| `{{duration}}` | 本任务耗时，例如 `3分12秒` |
| `{{finishedAt}}` | 完成时刻 |
| `{{serviceCount}}` | 单任务通知里恒为 `1` |
| `{{successCount}}` / `{{failedCount}}` | 单任务通知里为 `1 / 0`（成功）或 `0 / 1`（失败或取消） |
| `{{serviceList}}` / `{{successList}}` / `{{failedList}}` | 单任务通知里就是该服务名（或空串） |

- 设置页点变量标签会把占位符**追加到「成功内容」末尾**（不会插到标题或失败文案里），
  需要放到别处就手动粘。
- 预览每次改动都会用写死的示例数据（3 个服务、2 成功 1 失败、
  `dev → sit → prod`、耗时 `6分12秒`）实时重算，并且**总是同时渲染成功和失败两条**，好让你一眼比两边。
- 写错的变量名会**原样保留**（连 `{{}}` 一起显示），方便一眼看出拼错了，而不是被悄悄替换成空白。

### 托盘、窗口与单实例

程序常驻托盘，**点窗口右上角的关闭按钮只会隐藏到托盘，不会退出** ——
发布可能还在跑，误点关闭不该把程序杀掉。

| 操作 | 效果 |
| --- | --- |
| 点窗口关闭按钮 | 隐藏到托盘，程序继续在后台跑（发布不受影响） |
| 左键单击托盘图标 | 把窗口重新显示到前台 |
| 右键单击托盘图标 | 弹出菜单：显示主窗口 / 退出程序 |
| 菜单里选「退出程序」 | 真正退出 |
| 程序已在跑时再次启动 | 新进程立刻退出，把已有窗口唤回前台 |

托盘图标悬停提示为「Jenkins 发布管道」。托盘在独立线程里用 Win32 `Shell_NotifyIcon` 创建隐藏窗口实现，
建不起来不致命，只往 stderr 记一条日志继续跑；资源管理器重启后会自动重新挂上图标。

**程序只允许一个实例**，由命名互斥量 `Local\com.muedsa.multiple-jenkins-build-pipeline-tool.instance` 实现；
第二个进程打开命名事件通知第一个实例唤回窗口，并在 stderr 记下转发过来的参数与工作目录后退出。
重复双击图标不会开出第二个程序，也不会让同一批服务被发布两次。互斥量按应用标识命名，
**不是按 exe 路径** —— 开发和已构建的副本算同一个程序，后启动的照样会被拦掉。
开发时要两份同时跑，只能先退掉另一份。

托盘与单实例目前只在 Windows 上有实现；非 Windows 平台保留同名空实现，只保证代码可编译。

---

## 它是怎么调 Jenkins 的

用的都是标准 REST 接口，认证一律 **HTTP Basic（用户名 + API Token）**，每次请求都带。
`{jobPath}` 是 Job 名按 `/` 拆开、每段前面加 `job/` 拼出来的，所以
`team-a/order-service` → `job/team-a/order-service`；非 `A-Za-z0-9-_.~` 的字节按大写
百分号转义，空格和中文名都能过。

| 用途 | 请求 |
| --- | --- |
| 探测连通性 / 版本 | `GET {base}/api/json?tree=mode,nodeDescription,version` |
| 列出可构建 Job | `GET {base}/api/json?tree=jobs[name,fullName,url,_class]`（递归进容器，结果按名字排序去重） |
| 取 CSRF crumb | `GET {base}/crumbIssuer/api/json` |
| 触发构建 | `POST {base}/{jobPath}/buildWithParameters` 或 `POST {base}/{jobPath}/build` |
| 队列项查构建号 | `GET {queueUrl}/api/json?tree=executable[number,url],why,cancelled` |
| 查构建状态 | `GET {base}/{jobPath}/{n}/api/json?tree=number,building,result,duration,url,displayName` |
| 查 Pipeline 阶段 | `GET {base}/{jobPath}/{n}/wfapi/describe`（**非原生接口**，来自 Pipeline Stage View 插件） |

实现上几个值得知道的点：

- 用 token 而不是密码，所以在 Jenkins 2.528.x 收紧密码认证之后依然可用。
- **crumb 不缓存**：每次 POST 前现取一次，取到的字段名按 Jenkins 返回的 `crumbRequestField`
  原样当请求头。目标实例没开 CSRF 保护时（取不到 crumb）就直接不带，照样触发。
  同时开了 cookie 支持，保证 crumb 和会话能对上。
- 端点选择：服务带了参数就只走 `buildWithParameters`；**没带参数时先试 `build`**，
  如果 Job 其实定义了参数（Jenkins 回 `400 Nothing is submitted`），自动改走
  `buildWithParameters` 用 Job 自己的默认值。这是全流程里唯一一次「重试」，
  认证失败、403、404 之类不会换端点重打。
- 触发成功以 2xx 判定（新版 201，旧版可能 200），构建号要从队列项里读，
  所以「排队中」和「执行中」是两个阶段。
- 成功时 Jenkins 的 `Location` 头常常是**相对路径**（`/queue/item/12/`）。客户端会补成绝对地址，
  并去掉所有末尾斜杠 —— 否则拼查询串会得到 `/queue/item/12/?tree=` 这种取不到数据的地址。
  万一没有 `Location`，退回队列首页 `{base}/queue`。
- 队列项里 `cancelled` 为真（构建在排队时就被取消）会直接判失败并给出原因。
- **阶段接口是尽力而为的**：每轮轮询随构建状态一起请求 `wfapi/describe`；返回 404（没装插件）或
  响应读不懂时只试一次就不再打，本级退回按整条构建结果判定，不影响发布流程本身。
- 超时是**两段独立**的：等排队分配构建号最多 `timeout` 分钟，等构建结束又最多 `timeout` 分钟，
  所以一级最长可能占 `2 × 单次构建超时`。轮询超时会把 Jenkins 给的排队原因（`why`）带出来。
- 单次 HTTP 请求本身有 30 秒的客户端超时；轮询期间一次网络抖动就会把该级判失败（不重试）。
- TLS 走系统自带的 Schannel（`native-tls`），不引入 rustls/`aws-lc-sys`，
  因此在 MSVC 环境里不需要现编 C 代码。勾了忽略校验时，证书校验和主机名校验一起关。
- 错误会翻成人话，前缀是环境名：401「认证失败：请检查用户名和 API Token」、403「权限不足，
  或 CSRF crumb 校验失败」、404「找不到 Job「x」」、其它「Jenkins 返回 HTTP nnn + 前 200 字正文」，
  另有连接失败与响应解析失败两类。

---

## 开发

```
Cargo.toml / Cargo.lock             Cargo 工作区（crates/core、crates/app）
crates/core/                        与 GUI 无关的核心库 jenkins-pipeline-core
  src/lib.rs
  src/config.rs                     配置读写（JSON，不含 token）、v1→v2 迁移、规范化
  src/secret.rs                     API Token 存取（Windows 凭据管理器）
  src/jenkins.rs                    Jenkins REST 客户端：触发、排队解析、状态轮询、错误分类
  src/queue.rs                      发布队列：并行任务、逐级推进、QueueEvent 事件、日志
  src/notify.rs                     模板渲染、预览与耗时格式化（核心层不直接发通知）
  tests/jenkins_integration.rs      对着内置假 Jenkins 跑的集成测试
crates/app/                         GPUI 桌面应用 jenkins-pipeline-app（bin: jenkins-pipeline-tool）
  build.rs                          Windows 资源嵌入（exe 图标）
  assets/icon.ico / icon.png        应用图标（icon.ico 同时供托盘与 exe 资源使用）
  assets/icons/                     按需补充的 3 个 Lucide SVG（铅笔、云、空心圆）
  assets/app.rc                     把 icon.ico 作为资源 ID 1 编进 exe
  src/main.rs                       入口：单实例、托盘线程、GPUI 应用与窗口
  src/backend.rs                    ConfigStore / QueueRegistry 的应用层封装与事件通道
  src/platform.rs                   Windows 托盘、单实例、主窗口隐藏 / 唤回
  src/theme.rs                      深色配色与 gpui-component 主题覆盖
  src/widgets.rs                    按钮、输入框、徽章、勾选框等通用控件
  src/icons.rs                      图标构造器与资源加载（默认图标包 + 3 个额外 SVG）
  src/app_view.rs                   根视图状态、操作处理、异步事件循环与整体布局
  src/app_view/picker.rs            顶栏、提示条、服务选择器、开始按钮
  src/app_view/board.rs             队列卡片、日志面板、底部完成汇总条
  src/app_view/settings_ui.rs       流水线环境表单、通知模板与预览、使用说明
  src/app_view/modals.rs            服务编辑、远程 Job 选择、删除确认弹窗
tools/icons/                        图标源文件（DSL + 各尺寸 PNG）与渲染脚本
```

分层与约定：

- **核心层不依赖任何 GUI 框架**：`ConfigStore`、`JenkinsClient`、`QueueRegistry`、模板渲染都可以单独测试。
  队列通过 `Sink` trait 向外发 `QueueEvent { seq, logs, queue }` 与 `NotificationContent`，
  真实接口层的 `UiSink` 把两者塞进 `async_channel`。
- **界面层直接持有核心对象**：`Backend` 封装 `ConfigStore` 与 `QueueRegistry`，并维护一个 Tokio 运行时；
  网络请求（`spawn_probe` / `spawn_list_jobs`）和入队任务都在这个运行时里跑，结果以 `AppEvent` 发回界面线程。
  `AppView` 启动时用 `cx.spawn` 起一个前台事件循环，收到队列事件按 `seq` 丢弃旧事件、追加日志、触发重绘；
  收到通知事件就调用 GPUI 的 `show_system_notification`。**界面没有定时器轮询。**
- **GPUI 状态集中在一个根实体**：所有页面状态和表单的 `Entity<InputState>` / `Entity<TextareaState>` 都在
  `AppView` 里，点击回调直接修改自身字段；输入框用 `gpui-component` 的 `Input` / `Textarea`（自定义深色外框），
  保留中文输入法与选区能力。样式用 GPUI 的 `Div` 拼出来，不引入外部 CSS。
- **系统能力**：打开构建页面用 GPUI 的 `App::open_url`；Toast 用 GPUI 的 `App::show_system_notification`；
  托盘、单实例、关闭隐藏与唤回窗口在 `platform.rs` 里直接调用 `windows-sys` 的 Win32 API。
- 类型字段一律 camelCase，和核心层的 `#[serde(rename_all = "camelCase")]` 对齐；
  耗时用 `humanize_duration` 格式化（`1小时2分5秒` / `3分12秒` / `45秒`）。
- 配置目录和旧版保持一致：`%APPDATA%\com.muedsa.multiple-jenkins-build-pipeline-tool\config.json`。

跑测试：

```bash
cargo test --workspace
```

`crates/core` 的 38 个单元测试 + 19 个集成测试覆盖配置迁移、通知模板、队列状态与独立取消、
以及对着 `127.0.0.1:0` 假 Jenkins 的触发、排队、轮询、成功 / 失败 / 不稳定、
401、404、队列超时、`Location` 相对路径补全、文件夹递归、参数化 Job 的 400 回退、
以及地址/用户名/token 缺失的本地校验；`crates/app` 另有 5 个后端桥接测试（服务排序与重命名、
环境增删改排、入队前校验、模板预览），用临时目录、不碰真实凭据。

其中需要往**真实**系统凭据管理器写测试 token 的用例**默认跳过**（不想在你的凭据里留东西）。
要连这些一起跑，**必须单线程**，且需要显式打开开关：

```powershell
# PowerShell
$env:JENKINS_TOOL_KEYRING_TESTS = "1"; cargo test -- --test-threads=1
```

> 为什么必须单线程：Windows 凭据管理器的读写不是线程安全的，多个测试并发读写时
> 会偶发丢写（刚存进去马上读却读不到）。这是环境限制，不是被测代码的问题。
> 多线程下这些用例会自动跳过，不会误报失败。

> **还有个坑要留意**：用例里判断「是不是单线程」用的是 `available_parallelism()`，读的是进程
> 可用的 **CPU 核数**，不是测试线程数。所以在多核机器上，即使命令行加了 `--test-threads=1`，
> 这批用例依然会静默跳过 —— 输出里显示 `ok`，其实一行断言都没执行。
> 真要跑它们，得把测试进程限制到单核（例如用进程亲和性绑核后再跑）。

测试用的条目名一律以 `inttest-` 开头，跑完自行清理。

本地跑法：`cargo run -p jenkins-pipeline-app`（debug 会带控制台看 stderr 日志；release 则不弹控制台）。

### 应用图标

图标源文件在 `tools/icons/`（Snapshot DSL + 各尺寸 PNG），设计说明见该目录下的 README。

GPUI 版使用 `crates/app/assets/icon.ico`：

- exe 图标由 `crates/app/build.rs` 调用 `embed-resource` 把 `assets/app.rc`（`1 ICON "assets/icon.ico"`）
  编进资源表，资源管理器与任务栏直接显示；
- 托盘图标在 `platform.rs` 里读取内嵌的 `icon.ico` 字节，用 `CreateIconFromResourceEx` 建图标，失败时退回 exe 资源。

`icon.ico` 沿用了旧版手工组装的 ico（每个尺寸是各自设计的原图）：

| ico 档位 | 来源 |
| --- | --- |
| 16 / 24 / 32 / 48 / 64 | `tools/icons/release-pipeline-<尺寸>.png` 原图 |
| 256 | 512 主图 LANCZOS 缩一半（Windows 用 PNG 压缩存这一档） |

小尺寸下等比缩放会把箭杆缩进箭翼里、箭头糊成一团，所以不要偷懒只放一张大图让 Windows 缩放。
改了图标后，按上表重新组装 `crates/app/assets/icon.ico` 覆盖即可；`build.rs` 会跟踪资源变更并重新编译。
Windows 还会缓存 exe 图标，看不到变化时把 exe 挪个目录或重启资源管理器。

---

## 已知限制

- **只看 Jenkins 的构建结果，不解析构建日志**，也不抓控制台输出。
- **队列和日志都是内存态**：重启程序后列表清空，正在跑的任务也随之丢失（程序退出并不会
  中断 Jenkins 上已经开始的构建，它仍在服务器上跑）。服务清单、环境配置存在本机配置文件里，
  不跟着仓库走。
- **卡片上的取消图标只让本任务停止推进后续环境，不会调 Jenkins 的 `stop`/`kill` 接口** ——
  已经触发的构建会在 Jenkins 上继续跑完。取消标志只在**每一级开始之前**检查，
  排队或构建过程中点取消，要等这一级自己结束（成功、失败或超时）才生效。
- **没有「取消整个队列」「暂停」「失败自动重试」**，只能逐个任务处理。
- 阶段进度和「命中即放行」依赖 Jenkins 的 **Pipeline Stage View** 插件；没装插件、或 Job 是
  FreeStyle 这种没有阶段概念的 Job，就只剩环境级进度 —— 填了 stage 名也永远命中不了，
  本级会退回按整条构建结果判定。
- 一级可能占用两段各自的超时（等排队 + 等构建），最坏是设定值的两倍。
- 轮询期间的一次网络错误会直接把该级判失败，不做重试。
- 通知权限被拒或发送失败都是静默的，不会提示，也不会影响发布结论。
- 通知变量渲染器实际支持 14 个占位符，但设置页的变量标签只列出 11 个
  （`serviceName` / `reachedStage` / `failedStage` 没有标签，手写可用）。
- 托盘与单实例只有 Windows 实现；界面在非 Windows 平台可编译但平台集成是空实现。
- 构建产物是单个便携 exe（`target/release/jenkins-pipeline-tool.exe`），不再生成 MSI / NSIS 安装器；
  需要分发时直接拷贝 exe 即可，CI 也是上传 / 附加这个文件。
