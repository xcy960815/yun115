> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 当前状态

更新：2026-10-21

阶段：**M0/M1/M2 与 M3 全部已批准下载功能（单文件、多选批量、文件夹递归、暂停/继续、并发与限速设置、任务持久化与跨重启恢复）的代码、测试与打包已完成并通过本地验证；M2/M3 的真实账号验收均待用户自有 app_id 与扫码。**

应用现在具备运行时 app_id 设置、PKCE 扫码登录、token 刷新与钥匙串恢复、退出，只读文件列表、路径导航、分页、排序、类型/星标筛选和详情，以及完整下载链路：单文件、多选批量、文件夹递归、暂停/继续/取消/重试、SHA-1 校验、断点续传、原子不覆盖发布、任务记录持久化、跨重启恢复、并发与全局限速设置、打开文件/所在文件夹。写操作、回收站、搜索与托盘尚未实现。

真实 115 登录、真实目录浏览与真实下载尚未验证；本构建不能称为已完成真实账号验收的可用客户端。项目规则禁止使用参考应用、官方应用或他人的 app_id，因此没有从 `115-desktop`、`115-free` 或 `115-plus-desktop` 提取 app_id。

2026-10-21 本轮重新执行基线：`pnpm typecheck`、`pnpm build`、`pnpm test` 均通过（53 个 Rust 测试，另 1 个钥匙串测试默认忽略）；真实账号验收尚未开始，执行清单见 [analysis/acceptance-m2-m3.md](analysis/acceptance-m2-m3.md)。当前阻塞仍为用户自有 app_id 与扫码登录。

## M0 交付

- 三方基线、功能矩阵、unsupported/excluded 范围、安全不变量、体积预算、阶段验收与风险清单已写入 `analysis/rewrite-blueprint.md`。
- 项目规则、分层边界与验证矩阵已写入 `AGENTS.md`。
- 模块边界、凭证矩阵、应用隔离与网络边界已写入 `ARCHITECTURE.md`。
- 本文件作为后续会话的状态入口。

## M1 交付

- 官方 Tauri 2 + Vue 3 + TypeScript + Vite 模板改造，采用根目录 `src/` 与 `src-tauri/` 的标准布局。
- 产品名 `115 Free Next`，bundle ID `com.115free.desktop.next`。
- 单实例与窗口状态插件已注册；自有图标源文件 `app-icon.svg`。
- CSP 非空，capabilities 只绑定 `main` 并授予 `core:default`。
- release 启用 LTO、strip、`codegen-units=1`、`opt-level="s"`、`panic="abort"`。
- 钥匙串 service 固定为 `com.115free.desktop.next`，与 Electron 版隔离。

## M2 交付

### 核心

- `storage`：运行时 app_id 设置；`settings.json` 原子写入；目录 0700、文件 0600；版本校验；损坏时返回 `STORAGE`，不静默重置。
- `keychain`：`auth-session` 账号的读取、写入、删除；无条目返回空；写入失败显式报错，不回退明文。
- `http`：reqwest 系统 TLS；固定官方 host；禁止重定向；超时；Authorization 只由 core 注入；406/429 非授权请求 1 秒、3 秒两次退避；官方响应 envelope 与错误码归一化。
- `auth`：PKCE verifier/challenge；设备码；二维码 SVG data URL；轮询与取消；5 分钟本地登录超时；token 换取；刷新合并与并发互斥；40140116/40140119 清除凭证；40140117 保留凭证；退出与失效清理。
- `files`：`GET /open/ufile/files` 与 `GET /open/folder/get_info`；列表/详情字段校验；长 ID 保持字符串；排序、筛选、分页、路径；详情 DTO 丢弃 `pick_code`、SHA-1 与缩略图字段。
- `app`：settings、auth、files 编排；app_id 与登录状态快照；登录中或已登录时更换 app_id 被拒绝。

### Tauri 与前端

- 命令：`app_bootstrap`、`save_app_id`、`start_login`、`poll_login`、`cancel_login`、`logout`、`list_files`、`file_detail`。
- Tauri 层只做命令注册、参数形状、状态注入与稳定错误映射，不实现认证或文件业务规则。
- 前端使用 `src/api/desktop.ts` 的类型化 invoke 包装；只接收 app_id、显示字段、文件/目录操作 ID、二维码图片和状态码。
- 首次设置、扫码登录、取消、错误重试、目录导航、排序/筛选/分页、详情面板均已接入界面。

### 依赖

已批准并使用的依赖：`reqwest 0.13`（macOS 系统 TLS）、`tokio`（含 fs/io-util）、`serde_json`、`sha2`、`sha1`、`base64`、`url`、`qrcode`。未引入 `tauri-plugin-http`、SQLite、UI 组件库或前端二维码库。

## M3 交付（下载：单文件、批量、递归、暂停/继续与设置）

### 核心

- `download`：任务状态机 `queued/downloading/paused/completed/cancelled/failed`（终态幂等）；队列任务在拿到并发槽后才取 token；暂停、继续、取消、重试均返回任务视图。
- 并发与限速：`DownloadLimits` 是进程内共享设置，默认并发 3，范围 1–5；限速 0 表示不限速，否则 128–1,048,576 KiB/s。动态 `SlotGate` 控制并发槽，全局 `RateGate` 对所有 worker 共享速率预算；保存设置后立即作用于新任务和等待中的任务。
- 下载链路：`GET /open/folder/get_info` 取 `pick_code` 与 SHA-1（仅 core 内部流转）→ `POST /open/ufile/downurl` 表单 `pick_code` 换一次性下载地址，按响应内 `pick_code` 匹配并校验为 https 且有 host → 独立流式 client 下载（无总超时，重定向仅跟随 https、上限 5 跳；下载请求带 `Range: bytes=<offset>-`）。
- 落盘语义：临时文件为目标同目录 `.115free-next-download/<文件名>.part`；续传把已落盘分片重读进 SHA-1（不持久化中间摘要）；服务端忽略 Range（200 且 offset>0）时清空临时文件从头重下；单块读停滞 30 秒视为断流失败；进度事件每 200 毫秒节流。
- 暂停/继续：每个任务有独立控制信号和 worker 串行锁；暂停把状态置为 `paused`，worker 在块读取或限速等待处 flush + `sync_all` 后退出并保留 `.part`；继续重新排队并启动 worker，新 worker 等旧 worker 退出后再写同一分片。取消删除 `.part`；重试在旧 worker 仍持锁时返回 `DOWNLOAD_BUSY`。
- 批量下载：`download_batch` 一次接收最多 500 项，目标根目录必须存在并规范化为绝对路径；拒绝绝对路径、`.`/`..`、空段、反斜杠、超长组件和已存在父目录中的符号链接逃逸；父目录按需创建；逐项返回任务或错误。已有非终态任务占用同一路径时在入队阶段返回 `TASK_CONFLICT`；目标文件已存在时任务仍会创建，在 worker 下载阶段返回 `TARGET_EXISTS`，不覆盖。
- 文件夹递归：`plan_folder_download` 逐层分页读取列表（不取下载源），最多收集 500 个文件、扫描 2,000 个目录；名称清洗到 200 字节；同一计划内重复相对路径追加序号；返回 `truncated` 提示；空目录不重建。随后由 `download_batch` 入队。
- 校验与发布：写完 flush + `sync_all`，字节数与 SHA-1 均对官方值；发布用 `fs::hard_link`（目标已存在得 EEXIST → `TARGET_EXISTS`，原子不覆盖）后删除临时文件。取消、SHA-1 不一致与超长/非法路径删除临时文件或拒绝入队；`TARGET_EXISTS`、`DOWNLOAD_INCOMPLETE` 与网络失败保留临时文件供重试续传。
- 任务记录：`<应用数据目录>/downloads/tasks.json`，`version` 1，任务字段 `id/fileId/fileName/destination/status/bytesDone/bytesTotal/createdAt`；目录 0700、文件 0600；临时文件 + `fsync` + `rename` 原子写入，保存由异步互斥串行化；不保存 token、refresh_token、pick_code、下载 URL 或 SHA-1。超过 200 条时只清理最旧的终态记录。
- 恢复：启动时 `queued/downloading` 恢复为 `queued` 并按 `.part` 长度继续；`paused` 原样恢复为 `paused`，等用户继续；`completed/cancelled/failed` 原样保留展示。启动时若未登录，自动恢复的 `queued` 任务以 `AUTH_REQUIRED`/`AUTH_EXPIRED` 失败，`paused` 任务保持暂停；登录后手动重试。
- 记录损坏或版本不兼容时重命名为 `tasks.corrupt-<时间戳>.json` 后从空列表启动，保留原文件但不阻断应用启动（有意偏离蓝图的“报 STORAGE”）。
- `storage`：`settings.json` 增加 `downloadConcurrency` 与 `downloadRateLimitKib`；旧文件缺字段时使用默认值 3/0；越界或非整数返回 `INVALID_DOWNLOAD_SETTINGS`；保存 app_id 时保留下载设置。
- `files`：新增 `DownloadSource`/`get_download_source`/`get_download_url`，与既有详情解析共享 `DetailShape` 字段校验；下载地址只在 core 被校验与使用。
- `app`：`AppSnapshot` 暴露下载并发与限速值；新增保存下载设置编排。

### Tauri 与前端

- 命令：`download_file`、`download_batch`、`plan_folder_download`、`download_pause`、`download_resume`、`download_cancel`、`download_retry`、`download_snapshot`、`save_download_settings`；事件 `download:progress` 只携带任务 ID、展示字段、进度数字、状态与本地错误码，不含 pick_code、下载 URL 或 SHA-1。
- capabilities 在 `core:default` 外新增 `dialog:allow-save`、`dialog:allow-open` 与带 `{"path":"**"}` 范围的 `opener:allow-open-path`、`opener:allow-reveal-item-in-dir`。
- 前端：详情面板“下载到…”经系统保存对话框；下载面板常驻，展示进度/状态、暂停/继续/取消/重试，完成后打开文件或所在文件夹；下载设置表单支持并发与限速；文件表支持本页多选、批量下载结果逐项展示、文件夹行“递归下载…”、截断与失败提示。
- 错误码新增 `TASK_UNKNOWN`、`TASK_CONFLICT`、`TASK_STORAGE`、`DOWNLOAD_BUSY`、`SAVE_PATH_INVALID`、`TARGET_EXISTS`、`CANCELLED`、`DOWNLOAD_INCOMPLETE`、`SHA1_MISMATCH`、`LOCAL_FILE`、`INVALID_DOWNLOAD_SETTINGS`、`BATCH_TOO_LARGE`；`CoreError` 手工实现 `Serialize`。

### 依赖

M3 前已单独获用户批准：核心新增 `sha1`；桌面层新增 `tauri-plugin-dialog` 与 `tauri-plugin-opener`；前端新增 `@tauri-apps/plugin-dialog 2.8.3` 与 `@tauri-apps/plugin-opener 2.7.2`。本轮未新增依赖。

## 验收证据

2026-10-21 在 Apple Silicon、macOS 15.8.1 上完成 M3 完整下载功能的代码、测试与打包验证（M2 证据见表后说明，2026-10-20）。

| 项目                                                 | 证据                                                                                                                                                                                                                                                         |
| ---------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `pnpm typecheck`                                     | 通过                                                                                                                                                                                                                                                         |
| `pnpm build`                                         | 通过；JS 93.38 kB、CSS 11.84 kB、HTML 0.40 kB；gzip 合计 37,818 bytes                                                                                                                                                                                        |
| `pnpm test`                                          | 通过；53 个 Rust 单元测试（另 1 个钥匙串测试默认忽略）。覆盖原有鉴权/列表/下载测试，以及暂停/继续状态迁移、动态并发槽、批处理路径与符号链接逃逸、逐项错误、文件夹递归上限与重名后缀、`paused` 跨重启恢复、下载设置默认值/边界/旧设置兼容、限速字段与应用快照 |
| `pnpm tauri build`                                   | 通过；arm64、ad-hoc 签名；生成 `.app` 与 `.dmg`                                                                                                                                                                                                              |
| `codesign --verify --deep --strict`                  | 通过（`valid on disk`，满足 Designated Requirement）                                                                                                                                                                                                         |
| 打包应用启动（M3 冒烟）                              | 本轮未重复启动发布包：用户正运行 `pnpm tauri dev`，同 bundle ID 会触发单实例转发                                                                                                                                                                             |
| 115 真实接口                                         | 未调用；没有真实 app_id 可用                                                                                                                                                                                                                                 |
| 真实账号登录/文件列表/下载                           | 未验证                                                                                                                                                                                                                                                       |
| 真实暂停/继续、批量、文件夹递归、断流与 SIGKILL 恢复 | 未验证                                                                                                                                                                                                                                                       |

M2 关键证据保留（2026-10-20）：钥匙串显式集成测试通过；`cargo fmt --check` 当时通过；`codesign --verify --deep --strict` 通过；打包应用内用合成测试值验证 `save_app_id` IPC、`settings.json` 0600 与重启恢复（测试后已删除设置）；`dist` 无 115 域名；前端类型不含 token/pick_code/下载 URL/SHA-1。2026-10-21 本轮重新执行 `codesign --verify --deep --strict` 通过；未把格式化工具作为本轮门禁（仓库存在历史格式差异），新增代码按周围风格书写。

## 体积（2026-10-21，M3 完整包）

| 指标     | 实测                                                                                                             | 预算    |
| -------- | ---------------------------------------------------------------------------------------------------------------- | ------- |
| `.app`   | 4300 KB（`du -sk`，4.19 MiB），arm64                                                                             | ≤ 25 MB |
| `.dmg`   | 2,066,831 bytes（1.97 MiB）                                                                                      | ≤ 30 MB |
| 前端产物 | JS 93.38 kB（34.95 kB gzip）+ CSS 11.84 kB（3.11 kB gzip）+ HTML 0.40 kB（0.27 kB gzip）；gzip 合计 37,818 bytes | ≤ 2 MB  |

相对单文件下载版本增长来自批量结果、文件夹递归入口、暂停/继续与下载设置界面；仍远低于预算。

产物路径：

```text
src-tauri/target/release/bundle/macos/115 Free Next.app
src-tauri/target/release/bundle/dmg/115 Free Next_0.1.0_aarch64.dmg
```

## 应用隔离

| 维度           | Electron 版                              | 本应用                                                   |
| -------------- | ---------------------------------------- | -------------------------------------------------------- |
| 应用标识       | `com.115free.desktop`                    | `com.115free.desktop.next`                               |
| 数据目录       | `~/Library/Application Support/115 Free` | `~/Library/Application Support/com.115free.desktop.next` |
| 钥匙串 service | Electron safeStorage / 用户数据目录      | `com.115free.desktop.next`                               |
| 钥匙串账号     | 不共享                                   | `auth-session`；冒烟测试使用独立 `m1-smoke`              |
| 单实例         | Electron 自有机制                        | Tauri 插件，socket 路径由新标识派生                      |
| 产物名         | `115 Free.app`                           | `115 Free Next.app`                                      |

## 未验证或未实现

- 未取得用户自己的开放平台 app_id；未扫码、未换取真实 token、未验证真实刷新与 token 重启恢复。
- 未验证真实目录列表、两层子目录、真实分页、排序、筛选与详情接口。
- 下载：真实下载地址换取、真实字节流、SHA-1 与官方值对比、断流与断点续传、取消窗口、URL 过期重解析均未验证（开放平台暂停期间无真实账号可测）；下载引擎的断流 30 秒看门狗、Range 不支持回退为代码实现，无自动化与真实流验证。
- 已实现但未真实验收：多选批量、文件夹递归、暂停/继续、继续后的分片复用、全局限速与并发变更后的实际吞吐；真实批量上限、嵌套目录还原、截断提示、逐项失败展示均需真实账号与自建测试对象验证。
- 任务持久化的真实 SIGKILL/断电恢复未验证：当前只在单元测试中模拟重启（写入分片、保存记录、重新加载）；真实下载中断后的分片长度、hash 前缀与自动续传仍需真实文件验收；`paused` 跨重启恢复也只有单元测试覆盖。
- 批量与单文件下载对已存在的目标仍返回 `TARGET_EXISTS`，不会自动追加序号；批量内重复相对路径返回 `TASK_CONFLICT`；含反斜杠的相对路径被拒绝。文件夹递归计划只在计划内部重名时追加序号，不预检目标目录中的已有文件。
- 批量的父目录符号链接检查发生在入队时；检查后若本机其他进程把父目录替换成符号链接，worker 创建目录/写入时仍可能跟随。当前未做逐次写入前的重新校验，视为本机文件系统 TOCTOU 风险。
- 暂停时若 worker 正在取 token、换取下载地址或等待 HTTP 请求，暂停响应可能等到该请求返回；正在重读分片计算 SHA-1 时每 8 MiB 检查一次状态，超大分片仍可能有延迟。继续会启动新 worker，但会等待旧 worker 退出后才写分片。
- 恢复任务在启动时若未登录，`queued` 任务会失败（`AUTH_REQUIRED`），登录后需手动重试；`paused` 任务保持暂停。失败任务重启后保留 `failed` 状态但不保留具体错误文案（`error` 不入任务记录）。
- `.part` 路径只由目标目录与文件名决定，不绑定 file_id；不同云端文件保存到同一路径时会复用旧分片，SHA-1 不匹配后删除分片并失败，需重试。取消后立即对同一路径新建下载仍有短暂清理竞态，未自动化覆盖。
- 下载地址 host 集合未由官方文档确认；当前只校验 https 与 host 存在，未做 host 白名单（蓝图风险项，待真实验收时核对）。
- 全局限速按块写入后占用速率预算；取消/暂停正在限速等待的任务会让已写字节继续计入预算，可能使其他 worker 短暂等待。并发槽取消时已做唤醒补偿，但未做高并发压力测试。
- 打包应用内已用合成测试值验证 `save_app_id` 的 camelCase IPC、设置持久化与重启恢复；未验证真实 app_id 的开放平台权限，也未在本轮启动新发布包做下载 UI 冒烟。
- 钥匙串 ACL 与 ad-hoc 签名身份的关系未在重签/升级场景验证。
- 未实现写操作、回收站、搜索、上传、视频、离线下载、托盘、关闭到托盘、开机自启、自动更新。
- 只构建 arm64；未构建 x86_64，未在 macOS 11–14 实机验证。
- 未使用 Apple Developer ID，未公证；当前 ad-hoc 签名只适合本机验证。
- 单实例与窗口状态沿用 M1 证据；M2 未重新做完整多显示器与故障注入测试。
- 项目目录不是 git 仓库；未提交、未推送，参考仓库未修改。

## 已知风险与约束

- 2026-08-09 起，115 官方公告将面向第三方应用的 API 开放平台转入“服务调整优化”；外部报道称接口一度暂停。截至 2026-10-21 未确认全面恢复，M2 真实账号验收因此存在额外的不确定性。不能用官方端或他人 app_id 绕过，只能等用户自有 app_id 在开放平台可用后再验收。
- 不能使用 `115-desktop`、`115-free`、`115-plus-desktop` 或任何他人应用的 app_id；必须由用户在运行时填写自己的开放平台 app_id。
- 真实接口可能因开放平台权限、app_id 类型或文档变更而暴露未覆盖的字段；网络边界已严格校验，失败时返回本地错误码。
- token 刷新与钥匙串 ACL 的长期行为需要真实账号与签名变化验证。
- 文件列表解析比参考实现更严格：字段缺失或类型不符会拒绝整页，不会静默跳过。
- 406/429 退避阈值未由官方文档确认，只在非授权文件请求中做两次有限重试。
- 参考应用 UI 自动化不可复用；当前使用 core 测试、打包启动、Accessibility 检查与截图。

## 下一步

1. 按 [analysis/acceptance-m2-m3.md](analysis/acceptance-m2-m3.md) 逐项执行；先由用户在应用首次设置页填写自己的开放平台 app_id 并扫码，不在聊天、文档或代码中写下真实值。
2. 完成 M2 真实验收：扫码登录、token 换取、重启恢复、过期刷新、退出清理，以及只读目录浏览与详情。
3. 完成 M3 真实验收（只对自建测试对象）：单文件与文件夹递归的字节/SHA-1、取消/重试、`TARGET_EXISTS` 不覆盖、成功与取消路径无 `.part` 残留、断流后续传、暂停/继续、多选批量、并发与限速实际效果；用真实文件验证下载中强杀应用后重启自动续传，以及暂停任务重启后保持暂停；把实际下载域名校验结果补进文档。
4. M4（写操作 + 回收站）进入前需范围与破坏性操作边界单独确认。
5. 不提交、不推送，不修改参考仓库。
