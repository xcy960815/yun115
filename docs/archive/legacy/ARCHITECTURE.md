> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 架构地图

状态：M0/M1 完成并验收；M2 代码与打包完成，真实账号验收待用户自己的 app_id 与扫码；M3 下载（单文件、多选批量、文件夹递归、暂停/继续、并发与限速、任务持久化/跨重启恢复）已实现（真实下载验收待开放平台可用）。写操作、回收站、搜索与托盘尚未实现。

硬性约束见 [AGENTS.md](project-rules.md)，阶段与功能矩阵见 [analysis/rewrite-blueprint.md](analysis/rewrite-blueprint.md)，当前进度见 [AGENT-STATE.md](AGENT-STATE.md)。

## 真实调用链

```text
Vue 3 界面（src/）
  -> src/api/desktop.ts（类型化 invoke 包装）
  -> Tauri command（src-tauri/src/commands.rs）
  -> AppCore（src-tauri/src/app.rs）
  -> auth / files / download / storage / keychain / http
  -> 115 官方 /open/... 接口、qrcode 状态例外、系统钥匙串、本机设置文件
```

所有 115 请求由 Rust core 发起。前端不直接连接 115，不读取钥匙串，不接触 token、refresh_token、pick_code、下载 URL 或 SHA-1。

## M2/M3 命令

```text
app_bootstrap     -> 应用/核心版本、app_id、是否已配置、是否已登录、下载并发与限速
save_app_id       -> 校验并原子保存 app_id；已登录时拒绝更换；保留下载设置
save_download_settings -> 校验并保存下载并发（1–5）与限速（0 或 128–1,048,576 KiB/s）
start_login       -> 生成 PKCE 设备码与二维码 data URL
poll_login        -> 单次扫码状态查询；确认后换取 token 并写钥匙串
cancel_login      -> 取消指定登录并唤醒等待中的轮询
logout            -> 清除内存 session 与钥匙串条目
list_files        -> 只读文件列表、路径、分页、排序、筛选
file_detail       -> 只读文件详情
download_file     -> 建立单文件下载任务（排队/并行受管，返回任务视图）
download_batch    -> 按目标目录与逐项相对路径建立批量任务，返回逐项成功/失败
plan_folder_download -> 分页生成文件夹递归下载计划（最多 500 文件，返回截断标记）
download_pause    -> 暂停排队/下载中任务；刷盘并保留 .part
download_resume   -> 继续暂停任务；新 worker 等旧 worker 退出后复用分片
download_cancel   -> 取消任务；取消路径删除临时文件
download_retry    -> 终态任务重新排队；失败/取消可续传
download_snapshot -> 跨重启任务列表；启动时未完成任务自动续传，进度另有 download:progress 事件
```

Tauri command 只做参数形状、状态注入、调用 core 与稳定错误码映射；认证状态机、token 刷新、接口字段校验与文件映射均在核心模块。

## 目录

```text
.
├── src/
│   ├── api/desktop.ts       前端 IPC 包装与展示类型
│   ├── App.vue              首次设置、登录、文件浏览、批量/递归下载与下载设置界面
│   └── styles.css           自绘样式
├── src-tauri/
│   ├── src/
│   │   ├── commands.rs      Tauri 命令薄壳
│   │   ├── lib.rs           模块声明、插件、状态与命令注册
│   │   ├── main.rs          入口
│   │   ├── app.rs           settings/auth/files 编排与下载设置快照
│   │   ├── auth.rs          PKCE、登录状态机、token、刷新
│   │   ├── download.rs      下载任务、暂停/继续、动态并发槽、全局限速、批量入队、断点、SHA-1 校验、原子发布与任务 JSON
│   │   ├── plan.rs          文件夹递归计划、分页、名称清洗、重名后缀与上限
│   │   ├── files.rs         文件列表/详情/下载源映射
│   │   ├── http.rs          固定端点、请求与错误归一化
│   │   ├── json.rs          响应字段校验
│   │   ├── keychain.rs      钥匙串适配
│   │   ├── storage.rs       设置 JSON、任务 JSON 基础与权限
│   │   └── error.rs         稳定本地错误码
│   ├── tests/               集成测试（如钥匙串冒烟）
│   ├── capabilities/        主窗口最小权限
│   ├── icons/               自有图标产物
│   └── tauri.conf.json      窗口、CSP、打包配置
├── analysis/
│   └── rewrite-blueprint.md 阶段蓝图与验收矩阵
├── index.html
├── package.json
└── vite.config.ts
```

## 分层职责

### 前端 `src`

- 只负责展示、交互、导航与本地 UI 状态。
- 通过 `src/api/desktop.ts` 调用 Tauri；组件内不散落裸 `invoke`。
- 不发起 115 网络请求，不读取钥匙串，不接触 token、pick_code、下载 URL、SHA-1。
- 不把任何凭证写入 localStorage、sessionStorage 或 Pinia 持久化。
- 只展示 Rust 返回的展示字段与本地错误码；不拼接服务端原始消息。
- 登录轮询由前端命令驱动；M2 不使用 Tauri 认证事件。
- 下载入口使用 `@tauri-apps/plugin-dialog` 的保存对话框与目录选择对话框，以及 `@tauri-apps/plugin-opener` 的打开/显示，权限由 capabilities 作用域化授予；下载任务状态来自 `download_snapshot` 与 `download:progress` 事件。
- 批量选择只保存在当前页面内存；切换目录、刷新、重新加载或登录状态变化时清空，不写入持久化。文件夹递归先经 `plan_folder_download` 生成计划，再选择目录并调用 `download_batch`。

### Tauri 薄壳 `src-tauri/src/commands.rs` 与 `lib.rs` 的 `run`

- 注册插件、窗口、`AppCore` 状态与命令。
- 校验命令入参的基本形状；业务参数校验在核心模块复用同一套类型。
- 把 `CoreError` 映射为 `{ code, message }`；message 来自本地稳定文案。
- 不实现目录遍历、重试、分段、token 刷新等业务规则。
- 把核心模块的下载进度经 `AppHandle` 转发为 `download:progress` 事件，payload 为 `DownloadTaskView`（任务 ID、展示字段、数字进度、状态、本地错误码）。
- M2/M3 不发送文件内容或认证事件，避免绕过命令 DTO 的数据出口；下载管理器由 `setup` 组装（`AppCore` 借出 auth/http 引用注入，并传入应用数据目录与共享 `DownloadLimits`）并托管为 Tauri state，启动时异步恢复 queued 任务；暂停任务保持 paused。

### 核心模块 `src-tauri/src`（`app`/`auth`/`files`/`download` 等）

纯 Rust 业务逻辑，不依赖 Tauri API；与薄壳同属一个 crate，经单元/集成测试覆盖。

| 模块          | 职责                                                                                                                                    | 状态    |
| ------------- | --------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| `error`       | 稳定本地错误码与中文说明                                                                                                                | M2      |
| `json`        | 响应字段类型校验、ID 字符串保持                                                                                                         | M2      |
| `http`        | 固定端点、Authorization 注入、超时、退避、错误归一化                                                                                    | M2      |
| `keychain`    | service/account 命名空间；读写删除；不降级明文                                                                                          | M1/M2   |
| `storage`     | app_id、下载并发/限速设置、版本、原子写入、0600/0700                                                                                    | M2/M3   |
| `auth`        | PKCE、二维码、轮询、取消、token 换取、刷新、恢复、退出                                                                                  | M2      |
| `files`       | 列表、路径、分页、排序、筛选、详情、下载源/地址、敏感字段剔除                                                                           | M2/M3   |
| `download`    | 任务状态机、暂停/继续、动态并发槽、全局限速、批量路径校验与入队、流式落盘、SHA-1 校验、断点续传、原子不覆盖发布、任务 JSON 持久化与恢复 | M3      |
| `plan`        | 文件夹递归分页计划、名称清洗、重名后缀、500 文件/2,000 目录上限与截断标记                                                               | M3      |
| `app`         | settings/auth/files 编排、下载设置保存与应用快照                                                                                        | M2/M3   |
| 写操作/回收站 | 新建、重命名、移动、复制、删除、还原、清空                                                                                              | M4 规划 |

模块之间只通过显式类型交互。`auth` 不把 token 暴露给 `files` 或 Tauri 层；`files` 只接收当前请求的 access token，不持有钥匙串引用。

## 登录状态机

```text
未配置 app_id
  -> 首次设置页；不发起二维码请求

已配置 app_id，未登录
  -> start_login：生成 verifier/challenge，请求设备码，渲染二维码
  -> poll_login：等待 / 已扫码 / 确认 / 取消 / 过期
  -> 确认：deviceCodeToToken -> 校验 token -> 写钥匙串 -> 内存 session
  -> cancel_login：本地取消并唤醒等待中的轮询，不保存 token

已登录
  -> access token 未接近过期：直接使用
  -> 接近过期：refresh_lock 串行刷新；带旧 refresh_token 合并校验
  -> 40140116/40140119：清理内存与钥匙串，要求重新登录
  -> 40140117：保留凭证，退避后有限重试
  -> logout：清理 pending 登录、内存 session 与钥匙串条目

已配置 app_id，已登录
  -> 不允许更换 app_id；必须先退出
```

二维码内容只用于生成 SVG data URL，前端只接收图片。PKCE verifier 只在单次登录期间保存在 Rust 内存。

## 凭证与数据流

```text
二维码内容                  -> 前端仅显示 Rust 生成的图片
PKCE verifier / token       -> 只在 Rust 内存与系统钥匙串
session JSON                -> 钥匙串 service `com.115free.desktop.next` / account `auth-session`
文件列表/详情               -> core 提取展示字段与操作 ID
下载地址 / pick_code / SHA-1 -> 只在 core 请求与校验流程中使用，传输期间停留在 Rust 内存
```

### 敏感字段矩阵

| 字段                 | Rust 内存           | 钥匙串 | 任务 JSON        | 前端                | 事件 | 日志/错误 |
| -------------------- | ------------------- | ------ | ---------------- | ------------------- | ---- | --------- |
| access/refresh token | 是                  | 是     | 否               | 否                  | 否   | 否        |
| PKCE verifier        | 扫码期间是          | 否     | 否               | 否                  | 否   | 否        |
| pick_code            | 详情/取址请求期间是 | 否     | 否               | 否                  | 否   | 否        |
| 下载 URL             | 传输期间是          | 否     | 否               | 否                  | 否   | 否        |
| SHA-1                | 校验期间是          | 否     | 否               | 否                  | 否   | 否        |
| 文件/目录 ID         | 是                  | 否     | 是（仅恢复所需） | 是（导航/详情所需） | 否   | 否        |
| 文件名/路径          | 是                  | 否     | 是（仅恢复所需） | 是（展示）          | 否   | 否        |
| app_id               | 是                  | 否     | 设置 JSON        | 是（配置界面）      | 否   | 否        |

说明：

- `file_id` 是操作标识，不是凭证；前端为执行导航/详情/下载需要持有它，但不得写入文档或日志。
- 本地任务 JSON 只保存恢复所需的 file_id、展示名、目标路径、大小、状态与时间；恢复时重新调用官方详情接口取得 `pick_code`、SHA-1 与下载地址。
- `download:progress` 事件携带任务 ID、展示字段、数字进度与状态；pick_code、下载 URL 与 SHA-1 不进入事件或任务 JSON。

## 存储布局

```text
~/Library/Application Support/com.115free.desktop.next/
  settings.json          M2/M3：version、app_id、downloadConcurrency、downloadRateLimitKib
  .window-state.json     Tauri window-state 插件维护
  downloads/tasks.json   M3：version、任务数组（恢复元数据，无 URL/pick_code/token/SHA-1）
  downloads/tasks.corrupt-<时间戳>.json   记录损坏或版本不兼容时保留的副本
```

- M2 起应用自管的 `settings.json` 目标权限为 0600；存储模块初始化时把应用数据目录收紧到 0700。M3 的 `downloadConcurrency`（1–5）与 `downloadRateLimitKib`（0 或 128–1,048,576）带默认值，旧文件缺字段时按默认 3/0 加载。
- 原子写入：同目录临时文件 -> 写入 -> `fsync` -> `rename` 覆盖 -> 目录 `fsync`；禁止跨卷 rename；任务记录写入由异步互斥串行化。
- 设置文件损坏或版本不兼容时保留原文件并报 `STORAGE`，不静默重置；下载设置越界返回 `INVALID_DOWNLOAD_SETTINGS`。
- 任务记录损坏或版本不兼容时重命名为 `tasks.corrupt-<时间戳>.json`，本次从空列表启动；不阻断应用启动，原文件保留供排查。任务记录只用于恢复，重复下载的临时分片仍可被重新利用。
- 任务记录 `version` 为 1，字段为 task id、file_id、展示名、目标路径、状态、已下载/总字节与创建时间；目录 0700、文件 0600；终态记录超过 200 条时按创建时间清理最旧项，活动任务不清理。
- 启动加载时 `queued/downloading` 统一恢复为 `queued`，以 `.part` 实际长度作为初始进度并自动续传；`paused` 保持 `paused`，等用户继续；`completed/cancelled/failed` 保留展示。启动时未登录的自动恢复任务以 `AUTH_REQUIRED` 失败，登录后手动重试。
- M1 实际目录权限为 0755、`.window-state.json` 为 0644；M2 启动后目录已收紧为 0700。窗口状态文件只含几何信息。
- 首期不引入 SQLite；任务量增长后再评估。
- 下载临时文件在目标同目录 `.115free-next-download/` 下，命名 `<目标文件名>.part`（不含任务 ID；同一保存路径的重试/断点续传复用同一分片）；有非终态任务占用同一目标路径时拒绝新任务（`TASK_CONFLICT`）；下载完成校验 SHA-1 后以 `hard_link` 不覆盖语义发布；取消删除临时文件。批量下载在一次串行写入中保存全部新任务，任一记录写入失败时不留下半批任务。

## 应用隔离

| 维度     | Electron 版 115-free                | 本应用                                         |
| -------- | ----------------------------------- | ---------------------------------------------- |
| 应用标识 | `com.115free.desktop`               | `com.115free.desktop.next`                     |
| 数据目录 | Electron 用户数据目录               | Tauri app data 目录，按新 bundle ID 解析       |
| 凭证存储 | Electron safeStorage + 用户数据目录 | 系统钥匙串，service `com.115free.desktop.next` |
| 单实例   | Electron 自有机制                   | Tauri single-instance 插件，按新应用标识       |
| 产物名   | `115 Free.app`                      | `115 Free Next.app`                            |

钥匙串账号：生产 session 使用 `auth-session`；M1 冒烟测试使用独立 `m1-smoke`，不用于生产凭证。

## 网络边界

- 官方 API host 固定：`https://proapi.115.com`、`https://passportapi.115.com`。
- 唯一例外：`https://qrcodeapi.115.com/get/status/`，仅扫码轮询。
- 所有请求由 Rust 发起；不使用 `tauri-plugin-http`；前端 CSP 不允许外部连接。
- Authorization 只由 core 的 `HttpClient` 注入；调用方不能传任意 header。
- 请求禁止自动重定向；普通请求 30 秒、扫码状态 65 秒超时。
- 非授权文件请求遇到 406/429 做 1 秒、3 秒两次退避；授权错误不重试。
- access token 刷新遇到 40140117 保留凭证，退避后有限重试一次。
- 官方错误码归一化为本地错误码：
  - `40140116`：refresh_token 无效/解除授权 -> 清除凭证并要求重新登录。
  - `40140119`：refresh_token 过期 -> 同上。
  - `40140117`：access token 刷新太频繁 -> 不删除凭证。
  - `406` / `429`：平台限流 -> `RATE_LIMITED`。
  - `20018`：不得直接解释为登录失效；返回 `UPSTREAM_REJECTED`。
- 错误、日志与 UI 不拼接服务端原始消息；不记录 URL、请求头或请求体。
- 代理沿用系统网络设置；M2 不提供独立代理配置。

## 文件浏览契约

- 列表：`GET /open/ufile/files`，参数 `cid`、`offset`、`limit`、`o`、`asc`、`custom_order`、`show_dir`、`stdir`、`cur`，筛选使用 `type` 或 `star`。
- 详情：`GET /open/folder/get_info`，参数 `file_id`。
- 文件 ID/目录 ID 保持字符串，避免长整数精度丢失。
- 列表响应必须包含 `state`、`data`、`count`、`offset`、`limit`、`path`；分页 offset、limit、条目数量与总数不一致时拒绝。
- 文件条目校验 `fid`、`pid`、`fn`、`fc`、`fs`、`upt`、`ism`、`ico`、`isv`；目录大小固定为 0。
- 详情 DTO 只保留 `id`、`name`、`size`；`pick_code`、SHA-1、缩略图与 URL 不进入 DTO。
- 详情返回的 `file_id` 必须与请求一致。

## 错误与事件契约

- 错误使用稳定本地码：`AUTH_REQUIRED`、`AUTH_CANCELLED`、`AUTH_EXPIRED`、`LOGOUT_REQUIRED`、`RATE_LIMITED`、`NETWORK`、`UPSTREAM_REJECTED`、`INVALID_RESPONSE`、`INVALID_QUERY`、`INVALID_APP_ID`、`INVALID_DOWNLOAD_SETTINGS`、`KEYCHAIN`、`STORAGE`、`TASK_UNKNOWN`、`TASK_CONFLICT`、`TASK_STORAGE`、`DOWNLOAD_BUSY`、`BATCH_TOO_LARGE`、`SAVE_PATH_INVALID`、`TARGET_EXISTS`、`CANCELLED`、`DOWNLOAD_INCOMPLETE`、`SHA1_MISMATCH`、`LOCAL_FILE`。
- 本地码映射为固定中文说明；原始服务端消息只用于内部判断，不进入 UI、日志或任务记录。
- M2/M3 不发送认证事件；前端通过 bootstrap/poll 命令获得状态。
- 未来事件命名使用 `domain:event`，载荷不得包含敏感字段。
- 批量写操作与批量下载必须返回逐项结果，不能只返回整体成功；`download_batch` 的每项含相对路径、任务视图或本地错误。

## 前端安全配置

`tauri.conf.json`：

- `csp` 非空。生产 CSP 只允许 `'self'`、Tauri IPC 与内联样式；不允许 115 域名、`connect-src *` 或远程脚本。
- `devCsp` 单独放宽到 localhost HMR，仅开发使用。
- release 不启用 devtools；前端只加载本地构建产物，不使用远程页面。

`capabilities/default.json`：

- 只绑定 `main` 窗口。
- 只授予 `core:default`；M3 另加 `dialog:allow-save`、`dialog:allow-open` 与作用域化的 `opener:allow-open-path`、`opener:allow-reveal-item-in-dir`。
- 后续引入插件时只添加对应最小权限。

## 测试与验收

- Rust core 单元/集成测试不依赖 Tauri；截至 M3 完整下载功能共 53 个测试（另 1 个钥匙串测试默认忽略），覆盖 PKCE 向量、登录状态映射、取消唤醒、刷新合并保护、401 码映射、字段校验、错误归一化、敏感字段排除、设置权限与原子写入，以及下载状态机、暂停/继续迁移、动态并发槽、批处理路径与符号链接逃逸、逐项错误、文件夹递归上限/重名后缀、续传 hash 重建、任务记录字段白名单、0600/0700 权限、保存/回读、损坏保留、`queued` 与 `paused` 恢复、分片进度、终态跨重启与新目标冲突、下载设置默认值/边界/旧设置兼容。
- 钥匙串冒烟集成测试默认 `#[ignore]`，显式运行后写入、回读、删除随机标记。
- 前端 `pnpm typecheck`、`pnpm build`。
- 打包 `pnpm tauri build`，核对 `.app`、`.dmg` 与前端 gzip 体积，执行 `codesign --verify --deep --strict`。
- 打包应用内 app_id 回归：通过界面提交合成测试值，核对 `save_app_id` IPC、`settings.json` 0600 与重启恢复；验收后删除测试设置，不请求 115 接口。
- 真实账号回归：登录、刷新、token 重启恢复、列表、详情、退出；仍待用户自有 app_id。
- 真实下载回归：真实文件字节与 SHA-1、断流/断点、取消/重试、暂停/继续、批量/递归、并发/限速、SIGKILL 后重启续传；仍待真实账号。
- UI 自动化：Tauri macOS 无 Electron CDP 通道；使用 core 测试、打包启动、Accessibility 辅助检查与截图。
- 破坏性操作尚未实现，不进行真实数据测试。

## 体积测量

```sh
du -sh "src-tauri/target/release/bundle/macos/115 Free Next.app"
stat -f '%z' "src-tauri/target/release/bundle/dmg/115 Free Next_0.1.0_aarch64.dmg"
find dist -type f -print0 |
  xargs -0 -n1 sh -c 'gzip -c "$0" | wc -c' | awk '{s+=$1} END {print s}'
```

M2 实测（2026-10-20）：`.app` 3.8 MB、`.dmg` 1,866,779 bytes、前端 33,583 bytes gzip；均在预算内（应用 ≤ 25 MB、DMG ≤ 30 MB、前端 ≤ 2 MB）。

M3 完整下载功能实测（2026-10-21）：`.app` 4300 KB（4.19 MiB）、`.dmg` 2,066,831 bytes（1.97 MiB）、前端 37,818 bytes gzip；仍在预算内。

## M3/M4 规划

- M3：单文件/多选/文件夹递归下载；队列、暂停/继续/取消/重试、断点、SHA-1、任务 JSON、并发与限速、打开文件/目录。以上已实现；真实账号与真实文件验收待开放平台可用。并发默认 3、范围 1–5；限速 0 或 128–1,048,576 KiB/s；暂停保留 `.part`，取消删除 `.part`。
- M4：新建、重命名、星标、移动、复制、删除、回收站还原/永久删除/清空；破坏性操作二次确认，逐项结果。
- 上述功能进入开发前需重新确认范围、依赖、接口权限与真实账号测试边界。
