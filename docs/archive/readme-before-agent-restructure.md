> 历史 README 快照（2026-10-24 文档重组前）。验证数字与功能结论属于当时记录，旧路径和旧规则不作为当前指令。只调整 Markdown 归档链接；当前入口见 [AGENTS.md](../../AGENTS.md)。

# Yun115

独立第三方 115 网盘桌面客户端，macOS 优先。技术栈为 Tauri 2 + Vue 3 + TypeScript + Vite + Rust stable + pnpm。

当前状态：**M0–M3 之外，写操作（建目录/重命名/星标/移动/复制/删除，含重命名二次认证与批量分块）、回收站（列表/还原/一键还原全部/永久删除/清空）、搜索、离线云下载（链接/BT 种子、清空 flag 0–5）、上传（秒传/分片、OSS 回调校验、保留文件夹结构、任务持久化与重启恢复）与视频播放（本地代理、转码/源文件、进度保存与断点续播）均已实现，并对照 115-Desktop 1.5.6 编译产物完成契约核实（证据见 [analysis/](analysis/)）。全部真实账号验收仍待用户自己的 app_id 与扫码。** 应用支持运行时 app_id、PKCE 扫码、token 刷新（10 秒节流）/钥匙串恢复/退出，文件列表、路径导航、分页、排序、筛选和详情，以及完整下载链路（系统保存对话框、SHA-1 校验、断点续传、原子不覆盖发布、暂停/继续/取消/重试、多选批量、文件夹递归、任务记录持久化、跨重启自动恢复、并发与全局限速、打开文件）。托盘与深浅色主题已实现；上传分片级断点续传与自动更新未实现；本构建不是已完成真实账号验收的可用客户端。

注意：2026-08-09 起 115 官方公告将面向第三方应用的 API 开放平台转入“服务调整优化”，外部报道称接口一度暂停。截至 2026-10-24 未确认全面恢复；真实账号验收可能因此继续受阻。本项目不使用官方端或他人 app_id 绕过。

2026-10-24 已重新执行 `pnpm typecheck`、`pnpm build`、`pnpm test`，均通过（105 个 Rust 测试，另 1 个钥匙串测试默认忽略）。真实账号验收尚未开始；可执行清单见 [legacy/analysis/acceptance-m2-m3.md](legacy/analysis/acceptance-m2-m3.md)。

## 快速开始

环境要求：

- macOS 11 或以上，Apple Silicon（首期只支持 arm64）
- Node.js 22.12 或以上
- pnpm 10.x
- Rust stable 1.85 或以上（edition 2024；本次使用 1.94.0）
- Xcode Command Line Tools

```sh
pnpm install
pnpm tauri dev    # 开发模式，Vite + Tauri 窗口
pnpm tauri build  # 前端构建 + Rust release + macOS .app/.dmg
```

启动后直接进入主界面，无需填写 app_id 即可浏览各页面和管理本地设置。申请到 app_id 后，在「设置 → 开放平台」中配置，再主动进入扫码登录；未登录时不请求云盘数据。应用不内置、不读取参考应用或官方客户端的 app_id；真实值只在应用运行时输入并保存在本机设置中。

产物位于：

```text
src-tauri/target/release/bundle/macos/Yun115.app
src-tauri/target/release/bundle/dmg/Yun115_0.1.0_aarch64.dmg
```

## 检查

```sh
pnpm typecheck
pnpm build
pnpm test
```

`cargo fmt --check` 已作为 pre-commit 门禁通过；全仓库格式化已对齐。

钥匙串冒烟测试默认被忽略，避免普通测试写入登录钥匙串：

```sh
cargo test --manifest-path src-tauri/Cargo.toml \
  --test keychain_smoke -- --ignored
```

测试会向系统钥匙串写入一条随机临时标记，回读成功后立即删除，不涉及账号凭证。

## M2 已实现

- 运行时 app_id 设置；应用启动时从本机设置恢复，无配置时仍直接进入主界面，不发起二维码请求。
- PKCE verifier/challenge、设备码、二维码 SVG、扫码状态轮询、取消和 5 分钟本地超时。
- token 换取；access token 到期前刷新；刷新并发合并；40140116/40140119 清除凭证，40140117 保留凭证；退出时清除内存与钥匙串。
- 钥匙串 service `com.115free.desktop.next`、账号 `auth-session`；session 与 app_id 绑定；写入失败显式报错，不回退明文。
- 文件列表、根目录与子目录导航、上一级、刷新、分页、名称/大小/修改时间排序、全部/文档/图片/视频/星标筛选。
- 文件详情；详情 DTO 不包含 `pick_code`、SHA-1、缩略图或下载 URL。
- 官方错误码归一化为稳定本地码；错误消息不拼接服务端原文。
- 只使用固定官方 host：`proapi.115.com`、`passportapi.115.com`；扫码状态唯一例外为 `qrcodeapi.115.com/get/status/`。
- 前端只通过 Tauri IPC 接收展示字段、二维码图片和操作 ID；不接收 token、refresh_token、pick_code、下载 URL、SHA-1。

## M2 验收记录

2026-10-20 在 Apple Silicon、macOS 15.8.1 上完成代码、测试与打包验证。

| 项目                | 结果                                                                                                                     |
| ------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| `pnpm typecheck`    | 通过                                                                                                                     |
| `pnpm build`        | 通过；JS 80.43 kB、CSS 8.53 kB、HTML 0.40 kB                                                                             |
| `pnpm test`         | 通过；21 个 Rust 单元测试                                                                                                |
| 测试覆盖            | PKCE RFC 向量、登录状态映射、取消唤醒、刷新合并保护、错误归一化、字段校验、敏感字段排除、设置 0600/0700、原子写入        |
| 钥匙串集成测试      | 显式 `--ignored` 运行通过；临时标记已删除                                                                                |
| `cargo fmt --check` | 通过                                                                                                                     |
| `pnpm tauri build`  | 通过；生成 `.app` 与 `.dmg`                                                                                              |
| `.app`              | 3.8 MB（du），arm64；ad-hoc 签名，`codesign --verify --deep --strict` 通过                                               |
| `.dmg`              | 1,866,779 bytes；仍在预算内                                                                                              |
| 前端产物            | 33,583 bytes gzip（HTML + JS + CSS）                                                                                     |
| 打包应用启动        | 实际启动，显示首次设置页；`app_bootstrap` 返回应用/核心版本 0.1.0                                                        |
| app_id 保存与恢复   | 在打包应用界面提交合成测试值；`settings.json` 实际 0600，重启后登录页恢复该配置；未发起二维码/115 请求，测试后已删除设置 |
| 设置目录权限        | 打包应用启动后实际为 0700；`settings.json` 0600 已由单元测试与应用内操作验证                                             |
| 前端网络边界        | `dist` 无 115 域名/API host；CSP 禁止外部连接                                                                            |
| 真实 115 API        | 未调用；没有真实 app_id                                                                                                  |

### M2 尚未验收

- 用户自己的 app_id 尚未提供；未完成真实扫码、token 换取、token 重启恢复、过期刷新、退出清理。
- 未验证真实目录列表、两层子目录、真实分页、排序、筛选和详情。
- 已用合成测试值验证 `save_app_id` 的 camelCase IPC、设置持久化与重启恢复；未验证真实 app_id 的开放平台权限。
- 未验证 ad-hoc 签名变化后的钥匙串 ACL 行为。
- 后续轮次已补齐：视频断点续播、上传任务持久化与文件夹结构保留（见下方「后续轮次」）。自动更新仍未实现；只构建 arm64。

## M3 已实现（下载：单文件、批量、递归、暂停/继续与设置）

### 下载与校验

- `GET /open/folder/get_info` 在 Rust core 取 `pick_code` 与 SHA-1；`POST /open/ufile/downurl` 表单换取一次性下载地址，按响应内 `pick_code` 匹配并校验为 https。
- 专用流式客户端：无总超时；重定向仅跟随 https、上限 5 跳；请求带 `Range: bytes=<offset>-` 断点续传；单块读停滞 30 秒视为断流。
- 临时文件位于目标同目录 `.115free-next-download/<文件名>.part`；续传把已落盘分片重读进 SHA-1，不持久化中间摘要；服务端忽略 Range（200）时清空临时文件从头重下；进度事件每 200 毫秒节流。
- 校验通过后用 `fs::hard_link` 原子发布（目标已存在即失败，绝不覆盖），再删除临时文件；取消与 SHA-1 不一致删除临时文件；目标已存在、未完成与网络失败保留临时文件供重试续传。

### 暂停、恢复与任务记录

- 任务状态为 `queued/downloading/paused/completed/cancelled/failed`；暂停会等待当前块结束，刷盘并保留 `.part`；继续重新排队，等旧 worker 退出后复用分片；取消删除 `.part`；重试会重新排队并在旧 worker 未退出时返回 `DOWNLOAD_BUSY`。
- 任务记录写入 `<应用数据目录>/downloads/tasks.json`（version 1；任务 ID、file_id、展示名、目标路径、大小、状态、时间），目录 0700、文件 0600，临时文件 + `fsync` + `rename` 原子写入；不记录 token/refresh_token/pick_code/下载 URL/SHA-1，超过 200 条只清理最旧终态。
- 应用启动时加载记录：`queued/downloading` 恢复为 `queued`，按 `.part` 实际长度显示进度并自动续传；`paused` 保持暂停，等用户继续；`completed/cancelled/failed` 保留展示；损坏记录保留为 `tasks.corrupt-<时间戳>.json` 后空列表启动。启动时未登录的自动恢复任务会失败并提示登录，登录后手动重试。
- 同一目标已有活动任务时拒绝新任务（`TASK_CONFLICT`），避免两个任务共用 `.part`；旧记录中的重复活动目标只保留一个可恢复。

### 批量与文件夹递归

- 文件表支持本页多选；“下载所选到…”选择目录后一次入队，最多 500 项；逐项返回任务或错误，界面汇总成功数并列出失败项。
- 文件夹行“递归下载…”先分页读取目录并生成计划（不预先取下载地址），最多 500 个文件、扫描 2,000 个目录，恢复嵌套相对路径；名称清洗到 200 字节，计划内重名追加序号，空目录不重建；超过上限显示截断提示。
- 目标根目录必须是已存在的绝对目录；拒绝绝对项、`.`/`..`、空路径段、反斜杠、超长名称与已有父目录中的符号链接逃逸；父目录按需创建。
- 已存在目标文件时任务在下载阶段返回 `TARGET_EXISTS`，不覆盖；批量内重复相对路径或与非终态任务冲突时逐项返回 `TASK_CONFLICT`。

### 并发与限速

- 设置保存在 `settings.json`：并发默认 3，范围 1–5；限速默认 0（不限速），否则 128–1,048,576 KiB/s；旧设置文件缺少字段时使用默认值。
- 共享 `DownloadLimits` 驱动动态并发槽与全局限速；保存后立即作用于新任务和等待中的任务，不需要重启。
- 下载设置表单在下载面板内，保存后写入本机；无效值由前端与 core 双重校验。

### 命令与界面

- 命令：`download_file`、`download_batch`、`plan_folder_download`、`download_pause`、`download_resume`、`download_cancel`、`download_retry`、`download_snapshot`、`save_download_settings`；事件 `download:progress` 只携带任务 ID、展示字段、数字进度、状态与本地错误码。
- 下载面板常驻：展示进度/状态、暂停/继续/取消/重试，完成后可打开文件或所在文件夹；详情面板继续提供单文件“下载到…”。
- 文件夹递归入口在文件行；“递归下载…”运行期间显示分析状态；批量与递归结果面板可关闭。
- capabilities 增加 `dialog:allow-open` 用于选择下载目录，继续使用最小权限。

### M3 验收记录

2026-10-21 在 Apple Silicon、macOS 15.8.1 上完成代码、测试与打包验证。

| 项目                            | 结果                                                                                                                                                                                           |
| ------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `pnpm test`                     | 通过；53 个 Rust 单元测试（另 1 个钥匙串测试默认忽略）。覆盖状态机、暂停/继续、批处理路径与符号链接、逐项错误、递归上限与重名、`paused` 恢复、设置边界与旧设置兼容，以及既有鉴权/列表/下载测试 |
| `pnpm typecheck` / `pnpm build` | 通过；JS 93.38 kB、CSS 11.84 kB、HTML 0.40 kB；gzip 合计 37,818 bytes                                                                                                                          |
| `pnpm tauri build`              | 通过；arm64、ad-hoc 签名，`codesign --verify --deep --strict` 通过                                                                                                                             |
| `.app` / `.dmg`                 | 4300 KB（4.19 MiB）/ 2,066,831 bytes（1.97 MiB）                                                                                                                                               |
| 前端产物                        | JS 34.95 kB gzip + CSS 3.11 kB gzip + HTML 0.27 kB gzip                                                                                                                                        |
| 打包应用冒烟                    | 本轮未重复启动发布包：用户正运行 `pnpm tauri dev`，同 bundle ID 会触发单实例转发                                                                                                               |
| 真实 115 下载                   | 未调用；没有真实 app_id 与账号                                                                                                                                                                 |

### M3 尚未验收与限制

- 真实下载地址换取、真实字节流与 SHA-1 对比、断流/断点续传、取消与重试、下载域名核对。
- 真实暂停/继续、多选批量、文件夹递归、并发与限速的实际效果；暂停期间正在进行的 HTTP 请求不会被立即中断。
- 真实 SIGKILL/断电恢复：当前只在单元测试中模拟重启（保存记录 + 分片长度 + hash 重读），未用真实文件验证；`paused` 跨重启恢复只有单元测试覆盖。
- 已存在目标文件不会自动追加序号（`TARGET_EXISTS`）；批量内重复相对路径返回 `TASK_CONFLICT`；含反斜杠的相对路径被拒绝；文件夹计划不预检目标目录中的已有文件。
- 批量的父目录符号链接检查在入队时执行；检查后若本机其他进程替换目录，worker 写入仍可能跟随，存在本机文件系统 TOCTOU 风险。
- 启动时未登录的自动恢复任务会直接失败，登录后需手动重试；失败任务重启后不保留具体错误文案。
- `.part` 只按目标路径复用、不绑定 file_id；不同文件保存到同一路径时会先 SHA-1 失败并清理分片。取消后立即对同一路径新建下载存在短暂清理竞态。
- 下载地址 host 集合未由官方文档确认；当前只校验 https 与 host 存在，未做白名单。
- 自动更新仍未实现；只构建 arm64；未公证。视频播放、上传增强为 M3 后新增，见「后续轮次」。

## 后续轮次已实现（对照 115-Desktop 1.5.6 逐功能核实）

2026-10-24 完成 12 轮逆向对照（证据与逐条置信级别见 [analysis/](analysis/) 八份笔记）：
修复 6 处契约缺陷（OSS 回调误报成功、搜索筛选参数 `type`→`fc`、重命名二次认证静默失败、
refreshToken 刷新风暴风险、云下载清空 flag 缺档 3–5、下载器 flag 语义）、补齐 6 项行为
（一键还原全部、清空后核验、链接零宽/实体清理、rename 分块 500/300、结构上传、任务持久化）、
新增视频播放全链路。

### 功能与实现要点

- **写操作**：建目录/重命名/星标/移动/复制/删除；重命名触发二次认证时按
  `sign_check` 区间下载并 SHA-1 后重试；delete/move 按 500/300 静默分块。
- **回收站**：列表（`rb_pass`）、还原、一键还原全部（分页收集+1150 分批）、
  永久删除、清空（后自动复核）。
- **搜索**：类别筛选参数 `fc`；结果不含路径面包屑。
- **离线云下载**：链接（零宽字符/HTML 实体清理、`\n` 拼接）与 BT 种子
  （网盘内或本地种子、文件勾选）；删除、清空 flag 0–5；配额展示。
- **上传**：秒传（status 2）与 OSS 分片；回调结果校验（203/回调失败不误报成功）；
  保留文件夹结构（云端查重/建目录映射）；任务持久化 `uploads/tasks.json`
  （原子写、0600/0700、跨重启恢复为可重试中断）；同目标冲突拒绝。
- **视频播放**：`/open/video/play` 清晰度列表、字幕列表、进度保存与断点续播
  （`watch_end` 拦截）；本地代理 m3u8 改写 + Range 透传，地址不出进程；
  依赖零新增 crate。

### 尚未验收（全部需要真实账号，2026-10-24）

- **登录/用户**：真实 app_id 扫码、token 换取与重启恢复、过期刷新（10 秒节流）、
  退出清理、user/info 展示。
- **文件/搜索**：真实列表分页排序筛选、两层子目录、搜索（含 `fc` 筛选生效）、详情。
- **写操作**：建目录/重命名/星标/移动/复制/删除；**重命名改扩展名触发二次认证**
  的端到端路径；分块上限表现。
- **回收站**：还原/一键还原/永久删除/清空及复核；密码保护（`rb_pass`）场景。
- **下载**：真实地址换取、SHA-1 对比、断流续传、暂停继续、批量与递归（M3 原清单）。
- **离线**：链接/BT 添加、任务列表状态、删除/清空 flag 0–5、配额。
- **上传**：秒传命中、大文件分片、回调校验路径（含 203）、**目录结构创建**、
  重启恢复（中断标记+重试秒传回）、冲突拒绝。
- **视频**：清晰度切换、字幕列表、进度保存与**断点续播 seek**、
  WKWebView 对本地代理 m3u8 的实际播放与拖动。
- **工程**：`pnpm tauri build` 产物与体积复核（新增视频代理后未重测）、
  钥匙串 ACL 在签名变化后的行为。

## 安全边界

- 只允许调用 115 官方开放平台 `/open/...` 接口；唯一例外是官方 PKCE 文档列出的 `https://qrcodeapi.115.com/get/status/`，仅用于扫码状态轮询。
- `app_id` 只能由用户在运行时配置注入，代码库不内置任何 app_id；禁止使用参考应用、官方应用或他人的 app_id。
- token、refresh_token、pick_code、下载 URL、SHA-1 只存在 Rust 主进程和系统钥匙串；前端只接收展示字段和操作 ID。
- 前端不发起 115 网络请求，不使用 `tauri-plugin-http`，不携带 Cookie，不使用远程页面。
- CSP 不允许前端连接 115 域名；唯一媒体例外为 `media-src http://127.0.0.1:*`（视频经本地代理播放，播放/下载地址不出 Rust 进程）。capabilities 只绑定主窗口，除 `core:default` 外仅授予保存/选择目录对话框与作用域化的 `opener` 打开/显示路径权限。
- 错误、日志和文档不记录账号、文件名、目录名、文件 ID、token、下载 URL、pick_code；本地任务 JSON 只保存恢复所需的 file_id、展示名、目标路径、大小、状态与时间，不含 token/refresh_token/pick_code/下载 URL/SHA-1。
- 删除、永久删除、清空回收站等破坏性操作均已实现二次确认；本地下载绝不覆盖已有文件。

详细约束见 [legacy/project-rules.md](legacy/project-rules.md)，模块边界见 [legacy/ARCHITECTURE.md](legacy/ARCHITECTURE.md)，重写蓝图见 [legacy/analysis/rewrite-blueprint.md](legacy/analysis/rewrite-blueprint.md)；逐功能契约核实记录见 [analysis/](analysis/)。

## 目录

```text
.
├── src/                    Vue 3 前端（展示与交互）
│   └── api/desktop.ts      类型化 Tauri IPC 包装与展示类型
├── src-tauri/
│   ├── src/                Rust 核心与 Tauri 薄壳（命令、窗口、系统能力）
│   ├── tests/              集成测试（如钥匙串冒烟）
│   ├── capabilities/       最小权限
│   └── tauri.conf.json     CSP、窗口、打包配置
├── analysis/               逐功能契约核实记录（对照 115-Desktop）
│   （历史蓝图与验收清单在 legacy/analysis/）
├── index.html
├── package.json
└── vite.config.ts
```

## 参考基线

- 架构参考：[115-plus-desktop](https://github.com/lvzhenbo/115-plus-desktop)（MIT，Tauri 2 + Vue 3 + TypeScript + Rust）。
- 功能参考：115-desktop 1.5.6（仅作行为与页面观察，不复制代码、资源、图标或文案）。
- 安全与质量基线：115-free（官方 API 约束、token 隔离、测试、真实账号验收与打包纪律）。

本项目不修改上述参考仓库，也不把它们作为运行时依赖；不复制其 app_id、凭证或运行时配置。
