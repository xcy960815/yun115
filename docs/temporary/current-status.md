# 当前状态

状态整理日期：2026-11-13（app_id 已按用户决定固定；多账号已接通，真实账号验收未完成）。

## 本轮调整（2026-11-13，固定应用标识）

- 用户明确决定固定使用 `100195471`，不再等待或配置其他 app_id。Rust 使用常量创建认证管理器，移除 app_id 写入 IPC、配置状态 DTO、前端配置提醒及「开放平台」设置页。
- 旧设置的 appId 不覆盖程序常量，下载并发、限速与关闭到托盘偏好继续兼容；读取不重写原文件。保留旧格式固定字段的序列化兼容。钥匙串内其他 app_id 的账号仍保留原归属，不能被固定身份接管。
- 验证：145 个 Rust 测试通过，钥匙串冒烟保持 ignored；Clippy、类型检查、账号合成回归、相关 ESLint、格式与差异检查通过。浏览器合成数据中设置只保留账号/传输两页，可直接进入扫码页；已启动更新后的桌面开发版，供用户继续验收。
- 真实扫码的「服务响应格式异常」仍待排查，固定 app_id 不代表认证链路已验收。

## 本轮功能（2026-11-13，多账号保存、列表与切换）

- 「设置 → 账号」新增已保存账号列表、当前账号/需重新登录状态、添加与切换入口；已登录也可扫码添加，成功后保存并切换。取消不退出当前账号；重复扫码同一 app_id + user_id 更新原账号；重启恢复最近选择，退出仅清除当前账号凭证。
- 扫码页精简为单列卡片，仅保留标题、一句扫码指引、二维码、状态和操作；移除 Rust/token 技术说明、重复步骤及 app_id 展示/更换入口，app_id 已按本轮决定固定，不再有配置入口。已收到开发版热更新日志；类型检查、页面 lint/格式及账号状态回归通过。
- 二维码错误态合并到二维码区域，使用小图标、标题与原始安全错误文案，移除底部大块红色提示；失败时突出「重新获取二维码」，加载状态去重。浏览器错误样例已检查浅色/深色、重试与显示，真实「服务响应格式异常」原因尚未排查。
- 修复运行账号回归检查后登录页无法进入设置：测试 Vite 服务改用独立临时缓存并在结束时清理，避免覆盖开发实例的依赖缓存。此前设置页依赖返回 `504 Outdated Optimize Dep`；开发实例重启后，回归检查前后同一依赖 URL 均返回 200，浏览器实际点击「登录 → 设置 → 开放平台」通过。
- 沿用原钥匙串 service/account，version 2 vault 兼容旧单会话；保存失败不提交内存、不回退明文。前端只收展示信息和内部账号 ID。旧单会话首次成功识别用户 ID 后关联既有任务；无法确认归属的旧记录保留，不交给新账号。
- 传输管理器、任务目录与下载分片按账号隔离；旧任务继续用原账号，下载全局并发和限速保持共享。当前运行可后台继续，重启后非当前账号在再次选择时恢复；退出当前账号暂停其活动任务。
- 切换重建云数据页，关闭旧确认弹窗、种子预览及播放器；传输/播放 IPC 校验预期账号，事件携带账号 ID，前端拒绝迟到的旧快照、事件与操作回包。鉴权失效只处理请求原凭证，旧请求不能退出新账号。顺带补齐播放请求 `fileId` 的 camelCase 反序列化契约。
- 验证：`cargo test` 144 通过，钥匙串冒烟保持 ignored；Clippy `--all-targets -- -D warnings` 通过。`pnpm test:accounts` 通过合成 IPC、真实路由守卫和组件渲染检查添加/取消、失败回滚、账号切换、即时清空列表、迟到回包与 A→B→A 快照竞态；不是云端业务验收。`pnpm typecheck`、相关 ESLint、Prettier、Rust 格式与 `git diff --check` 均通过。
- 未验证：真实钥匙串迁移/持久化、扫码、两账号切换及后台真实传输。原生开发窗口暂未由自动化工具接管；浏览器已用合成数据完成设置导航、扫码错误态与深浅色截图检查。已启动 Tauri 桌面开发版交由用户扫码，尚无完整双账号切换与重启恢复验收结果；未读取实际凭证或任务记录。
- 运行时待排查：开发版启动日志出现 `Failed to resolve component: n-progress`，尚未定位页面和处理；本次仅精简扫码页。

## 上一轮功能（2026-11-13，云下载链接自动分批）

- 用户可输入超过 100 条链接；Rust 全量清理与校验后按 100 条顺序提交，目标目录一致，保持链接顺序与重复输入，不并发轰炸接口。
- 单项明确失败仍处理下一批；请求失败或响应不完整则停止，返回先前结果、当前批待核对项及后续未提交项。批次中的鉴权失效继续执行登录态失效处理，保留已经创建的结果。
- 添加弹层显示成功/失败/待核对/未提交及数量；输入框仅保留明确失败与未提交链接，避免重发已成功或结果不明的任务。全部成功才自动关闭。
- 验证：`cargo test` 133 通过（新增 8 个分批/结果核对测试），钥匙串冒烟测试保持 ignored；Clippy `--all-targets -- -D warnings`、Rust 格式、`pnpm typecheck`、相关前端 ESLint、Prettier 与 `git diff --check` 通过。覆盖 1/100/101/200/205 条、清理后分批、中途断网/鉴权失效/限流、单项失败、异常响应与结果顺序；未在真实账号创建云下载任务，未做原生窗口联调。

## 上一轮功能（2026-11-13，上传排队与暂停/继续）

- 修复上传满载时先改为 `Hashing` 再检查容量导致任务无 worker 的问题；领取时保留 worker 所有权，退出后释放容量并唤醒队列。
- 新增 `upload_pause` / `upload_resume` IPC、前端 API、上传行按钮和右键菜单；排队、准备中和上传中均可暂停，继续回到队列。中断在途异步操作，防止立即继续产生重复 worker 或被迟到状态覆盖。
- 暂停与已确认分片落盘，重启后保持暂停；继续核对远端分片。持久化等待状态锁，避免锁竞争丢失续传元数据；哈希读取不再计为上传字节，已完成任务恢复显示完整进度。
- 源文件大小变化拒绝继续，修改时间变化丢弃旧分片。旧版仅保存亚秒 mtime 的记录首次继续可能回退重新上传，避免混用旧文件分片。
- 验证：`cargo test` 125 通过（新增 7 个上传回归测试），钥匙串冒烟测试保持 ignored；Clippy `--all-targets -- -D warnings`、Rust 格式、`pnpm typecheck`、相关前端 ESLint、Prettier 与 `git diff --check` 通过。真实秒传、OSS 分片与暂停/继续尚未进行账号验收，未做原生窗口上传联调。

## 先前功能（2026-11-09，分析下载速度）

范围：对齐 115-Desktop 1.5.6 详情抽屉「分析下载速度」。证据：Nuitka 常量序 `s`/`c`/`us`/`uc`（打包形态 `wswcaus`+`uc`）；OpenList 公开 CDN 例 `s=524288000&us=5242880000&uc=10&c=0`。

- Rust：`DownloadSpeedInfo` + `parse_download_speed_info` + `analyze_download_speed`（get_download_source → get_download_url → 解析 query → **丢弃 URL**）；IPC 只回传限速数字。
- 错误文案：`PICK_CODE_MISSING` / `DOWNLOAD_URL_FAILED` / `SPEED_INFO_MISSING`。
- 前端：详情「文件 ID」行旁按钮；弹层三行（单线程速度 / 总速度限制 / 总线程数），MB/s 或 KB/s；不展示 InfoLevel 绿/黄标签。
- 验证：`pnpm test` 118 通过；`pnpm typecheck`、`pnpm lint:rust`（clippy `-D warnings`）、相关前端 ESLint 通过。未做真实账号 downurl 验收。

## 上一轮功能（2026-11-09，跳过真实账号）

范围：分享可否走 Open API、视频播放器接线缺口、云下载 `MAX_ADD_URLS`、macOS `magnet://`、状态文档。未做登录/扫码/抓包。

### A. 分享 Share — 文档化不可做（保持占位）

- 依据：`docs/archive/analysis/offline-tasks.md` 原应用完整 `/open/` 清单为 auth、folder、ufile、upload、rb、offline×7、user/info、video（play/history/subtitle/video_push），**无 share list/create/cancel**。
- `docs/archive/legacy/analysis/rewrite-blueprint.md`：分享/转存需 Cookie，不在 `/open/...` 范围；产品边界禁止 Cookie API。
- 结论：不能仅靠 Open API 做 list/create/cancel；`SharePage` 保持占位并写明缺端点，不接假 IPC/UI。

### B. 视频接线 — 已补前端缺口（真实播放待验收）

- Rust：`pick_code` 参数、play 不传 `definition`、本地代理/SRT→VTT/续播读取此前已对齐（见 2026-10-28 取证）。
- 修复：`VideoPlayerModal` 打开结果回填清晰度时不再二次 `video_open`；字幕轨不再按代理 URL 扩展名过滤（代理路径无 `.srt/.vtt`，原过滤会丢掉全部轨）。
- 未验证：WKWebView 实际播放、拖动、切换清晰度、字幕显示与真实续播（需账号）。

### C. 云下载 — batch 已对齐；清空 flag 静态已齐

- `MAX_ADD_URLS`：50 → **100**（对齐参考 `batch_size`）；批内仍用换行连接（与参考一致）。
- 清空 flag 0–5：Rust 枚举 + IPC + 页面按钮/右键（含 `doneWithFile`/`allWithFile` 警告）此前已接；本轮仅核对，无行为改动。
- 未验证：真实任务添加/清空的服务端破坏范围。

### D. magnet:// — 已接线（macOS 需安装包验收）

- 接入 `tauri-plugin-deep-link`，`tauri.conf.json` 注册 desktop scheme `magnet`；`single-instance` 启用 `deep-link` feature。
- 收到 magnet 后亮主窗、入队，并 `emit("offline:magnet")`；前端 `take_pending_magnets` + 事件跳转云下载并打开「添加链接」预填。
- **Blocker（验收）**：macOS 不能运行时注册 scheme；仅打包安装到 `/Applications` 的 `.app` 可被系统 `magnet://` 唤起。`pnpm tauri dev` 无法完整验 scheme。

## 静态取证补记（2026-10-28）

无 app_id / 无登录态下，用 Nuitka 常量 blob 与反汇编核对参考应用 1.5.6
（`app.cpython-311-darwin.so`，SHA-256 `42d097…5fecf`），未启动应用、未抓包。
完整证据与偏移见 [rea-static-findings-2026-10-28.md](./rea-static-findings-2026-10-28.md)。

- `ufile/copy`：≤100 个 ID 单请求，>100 按 100 分块。`copy_files` 已按
  `COPY_CHUNK = 100` 分块并合并逐批结果。
- 云下载多链接：参考应用 `batch_size = 100`、`"\n"` 连接；yun115 仍以
  `MAX_ADD_URLS = 50` 限制单次输入，低于该阈值，未改。
- 视频 play/subtitle：参数是 `pick_code`（非空），不是 `file_id`；play 不传
  `definition`，清晰度由响应字典选择。`video.rs` 已改参，`app.rs` 在 core 内
  按 `file_id` 解析一次 `pick_code` 复用；源文件模式不再重复取下载源。
- 下载 UA 未改：参考应用默认 UA 绑定 115Browser，但允许设置覆盖；没有运行时
  证据表明网关/CDN 强制该 UA，不把伪装 UA 当作修复。
- 验证：`cargo test` 112 通过，clippy `-D warnings`、`cargo fmt --check`、
  `pnpm typecheck`、`pnpm build`、ESLint、Prettier、`git diff --check` 通过。
- 未验证：真实账号下的 copy 分块、play/subtitle 的 `pick_code` 请求与下载 UA；
  copy 分块中途失败的部分结果语义仍需实测。

## 本轮样式架构（2026-10-26，SFC scoped less + layout）

对齐 study-java-vue：`App.vue` 仅 providers + `<router-view />`；布局在 `src/layouts/AppLayout.vue`；页面/组件样式为 `<style lang="less" scoped>`（partial `@import`），已退役 CSS Modules。全局仍仅 `global.css`（tokens/base/naive-portals）。说明见 [css-modules-migration.md](./css-modules-migration.md) 与前端页面标准。

## 本轮样式细节（2026-10-26，窗口截图复检）

对照 115-Desktop 1.5.6 运行窗口截图（ScreenCaptureKit 窗口捕获，ThemeMode Dark、ThemeColor `#007aff`、窗口 1000×700）。配置见 `~/Library/Application Support/115-Desktop/config.json` 的 QFluentWidgets。未为对齐增加假功能（全局文件搜索、百宝箱、标题栏右侧工具等仍推迟）。

- 深色标题栏改为与侧栏同色 `#19212a`（原 `#272e37`）；标题栏搜索底仍为 `#272e37`。
- 表头 sticky 底改为 `--panel`（深色采样 `#2b333c`）；侧栏宽 73px（边缘采样）。
- 设置页行卡片略收紧（min-height 62px）；不新增设置项。
- 列表空态 `ListEmptyState.vue`、表头 34px、PingFang SC 等上一轮密度改动保留。

## 当前方向与阻塞

- 功能开发已在推进，样式对齐并行开展；每次聚焦一个小功能或页面。
- 用户正在申请自己的 app_id，之后在设置中配置并主动登录。无需 app_id 即可进入主界面、浏览页面和本地设置。
- 真实账号验收尚未完成。开放平台当前可用性未在本轮核实，不用历史公告推断今天必然可用或不可用。

## 实现与验收分开看

| 模块      | 现有代码范围                                                                                                           | 仍需验证/明确限制                                        |
| --------- | ---------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- |
| 认证/用户 | PKCE、钥匙串、刷新合并与 10 秒节流、退出、用户信息                                                                     | 真实扫码、token 生命周期、重启恢复与签名变化后的 ACL     |
| 文件/搜索 | 导航、分页排序筛选、详情、搜索 `fc`                                                                                    | 真实数据、目录层级与搜索筛选                             |
| 写操作    | 建目录、重命名二次认证、星标、移动/复制/删除及分块                                                                     | 二次认证、批量边界、失败反馈的端到端路径                 |
| 回收站    | 列表、还原/还原全部、永久删除、清空及复核；原位置跳转（cid）                                                           | 密码场景；不传 tid 的清空契约仍未实测；目标目录是否仍在  |
| 下载      | Range/SHA-1、不覆盖发布、暂停/重试、批量/递归、持久化、限速                                                            | 真实字节、断流/重启、并发限速；路径竞态等历史风险见归档  |
| 上传      | 秒传/OSS 分片、回调校验、目录结构、任务与分片持久化、暂停/继续、排队调度修复                                           | 真实 OSS/秒传及暂停/继续；暂停跨重启保留，活动中断可重试 |
| 云下载    | 链接清理与每批 100 条自动顺序提交、部分结果保留、BT 预览选择、任务/配额、flag 0–5、徽标、弹层、magnet deep link 已接线 | 真实任务与破坏范围；多页徽标；magnet 需安装包唤起验收    |
| 视频      | 转码/源文件、本地代理、字幕代理轨、进度保存/续播；播放器二次打开与字幕过滤已修                                         | WKWebView 播放、拖动、切换、字幕显示与真实续播           |
| 桌面/样式 | 托盘、关闭到托盘、单实例、深浅色/系统主题                                                                              | 视觉逐页对齐未验收；新增功能后的发布包需复核             |
| 分享/更新 | 分享页占位（Open API 无 share 端点）；设置页「检查更新」已接 updater；端点/公钥仍为占位                                | 分享需 Cookie，不做；更新端点与签名私钥未配置            |
| 缩略图    | 判定为开放平台不可得，列表维持后缀图标（见归档 thumbnails.md）                                                         | 若官方后续在 Open API 提供 thumb 字段再评估              |

## 样式对齐线进度（2026-10-25）

以 115-Desktop 1.5.6 运行截图为依据逐页对齐；方法与框架资产见 [前端页面标准](../../.agents/standards/frontend-page-patterns.md) 与 [逆向分析标准](../../.agents/standards/reverse-engineering.md)。每轮 `pnpm typecheck`、`pnpm build` 通过，并在浏览器 1000×700 截图对照；真实 Tauri 窗口已验证标题栏、设置搜索和深色页面，深色令牌已按参考端深色模式截图重新采样。

已完成并推送：

- `8886ca1` 公共框架 + 主页：令牌（#007aff/#f0f4f9/#f7f9fc）、73px 窄侧边栏 `AppSidebar.vue`、主页重排（操作面板/手写表格/底栏/悬浮刷新）、`formatDate` 改 `MM-DD HH:mm`、开发预览桩 `devPreview.ts`。
- `af3f631` 回收站：页题+说明+右上动作、手写表格（原目录/状态列）、每页显示选择器、底栏。
- `23037b2` 云下载：无底色操作行（删除/清空系列）、紧凑添加表单、双行任务表、参考端样式空态、配额说明。

本地已提交（2026-10-25，未 push）：

- `da9cfc5` 传输/设置/登录/标题栏样式线：传输页下载/上传双 Tab、任务表与空态；设置页账号/传输设置/开放平台分类与行卡片；登录页二维码/说明双栏与状态；38px macOS overlay 标题栏、拖拽权限和 1000×700 默认窗口。真实 Tauri 窗口已验证红绿灯、拖拽移动和设置页切换；参考端右侧工具图标未迁移。
- 设置页标题栏搜索：`AppTitlebar.vue` 仅在设置路由显示居中搜索框，`useSettingsSearch.ts` 提供前端临时查询；`SettingsPage.vue` 覆盖账号/传输/开放平台当前可见设置项，匹配标题、说明与关键词，结果点击切换分类并清空，空结果、清除按钮和 Escape 完整；未登录、加载、错误和已登录账号行按当前状态生成结果，不伪造不可见设置。浏览器 1000×700 与 860×620、真实 Tauri 1000×700 均已验证输入、结果点击与拖拽边界。

2026-10-25 第二轮样式对齐（当前工作区，未提交）：

- 深色主题按参考端深色截图重新采样：页面 `#202831`、侧边栏 `#19212a`、标题栏 `#272e37`、面板 `#2b333c`、行 `#242c35`、强调色 `#298fff`、侧栏激活 `#3f464d`、表头文字 `#cbcbcb`；同步更新 `naive.ts` 的深色覆盖和弹层 30% 遮罩。
- 表格微调：列头居中；亮色行底 `#f2f4f7`、深色行底 `#242c35`；选中行亮色 `#e7e8eb`、深色 `#2f363f`，保留 4px 强调色左竖条；选中悬停亮色 `#dfe1e3`、深色 `#363d45`；回收站表头改为「原位置」。
- 云下载「添加任务」改为 `NModal` 弹层，主按钮与下拉箭头拆分：支持链接/BT 两种模式、文件夹 ID、种子预览、配额与结果/错误；X、Escape、遮罩可关闭，写入失败保留弹层，全部成功自动关闭。深色弹层使用参考端中性灰面板 `#2b2b2b`、输入区 `#222222`、次要按钮 `#373737`、禁用主按钮 `#434343`。参考端的「精简模式」、TXT/torrent 拖放区、目录选择器和 TXT 建文件夹复选框没有对应真实功能，未做假控件。

本轮已实现（2026-10-26，Open API / 本地能力范围内）：

- 云下载清空：补齐 `doneWithFile` / `allWithFile` UI 入口（flag 4/5，含源文件警告）。
- 侧边栏云下载徽标：轮询离线任务列表统计进行中（status 0/1），最多扫描 8 页。
- 回收站「原位置」：解析开放平台 `cid` 为 `parentId`，可点击跳转主页对应目录（`?folderId=`）。
- 云下载弹层：精简模式、`.torrent`/`.txt` 拖放与选择、目录选择器（`list_files`）、TXT 文件名建文件夹（`folder/add`）。
- 目录选择器补强：改为独立 `NModal`（不再嵌在添加任务弹层内），避免嵌套挤布局；显示当前目录名；加载中或出错时禁用确认；增加请求竞态保护，并按 200 项分页「加载更多」（下一页 offset 用 `page.offset + page.files.length`）。
- 自动更新：接入 `tauri-plugin-updater` + 配置占位；端点/签名未就绪，见 README。
- 文件页右键菜单：`NDropdown` manual 触发；行内打开/下载/重命名/星标/移动/复制/删除，空白处刷新/上传/新建；多选右键保留选区，否则先单选再出菜单；预览态写操作走 `liveAccessError`。
- 回收站/传输/云下载右键菜单：沿用文件页 `NDropdown` manual 模式；回收站还原/永久删除/打开原位置/刷新；传输页按任务状态暂停/继续/取消/重试/打开/所在文件夹（已是 `.files-table`，未改 NDataTable）；云下载删除/含源文件删除与各清空动作/刷新。
- 文件页键盘：Delete/Backspace 删除选中（仍走确认）、⌘/Ctrl+R 或 F5 刷新、⌘/Ctrl+A 全选；输入框/可编辑区不拦截。
- 设置页「检查更新」：调用 `tauri-plugin-updater` 的 `check()`；无端点/公钥或非 Tauri 环境时给出说明，不自动下载安装。
- 右键菜单：四页共用 `useContextMenu`；文件页快捷键目标判断抽到 `utils/keyboard`。
- 风格清理：`pnpm typecheck`/`pnpm lint`/`pnpm lint:rust`（clippy -D warnings）与 `pnpm test`（111 通过）通过；video 命令参数与其它 IPC 统一为 snake_case（前端仍传 camelCase）。

待办 / 明确推迟：

1. 参考端标题栏右侧工具图标与全局文件搜索入口：无对本项目已有能力的一一映射，不做假按钮；设置页搜索已完成。
2. 分享（已核实 Open API 无端点）、缩略图、Cookie API、回收站密码、WebDAV、参考端「定时清空」：产品边界禁止或开放平台不可得。
3. 真实账号验收：云下载写操作、回收站跳转目标目录是否仍存在、徽标与多页任务统计，均需登录后验证。

前端主题和开发浏览器样例可能仍有并行改动，接续时检查最新差异；播放器字幕过滤与清晰度回填本轮已修，仍不宣称 WKWebView 已验收。浏览器样例只供布局观察。

## 验证记录的范围

- 2026-11-09 本轮（无账号）：`cargo test` 114 通过（含 `normalize_urls_accepts_hundred…`、`magnet_deep_link::keeps_only_magnet_scheme`）；`cargo clippy --all-targets -- -D warnings`、`cargo fmt --check`、`pnpm typecheck`、目标文件 ESLint/Prettier、`git diff --check` 通过。未跑 `pnpm tauri build` / 系统 magnet 唤起；未做真实播放与云下载写操作。

- 2026-10-25 样式线：`pnpm typecheck`、`pnpm build`、Prettier、ESLint、`git diff --check` 通过；浏览器 1000×700 对照传输/设置/登录；真实 Tauri 1000×700 验证标题栏 overlay、红绿灯位置、拖拽移动和设置页切换；登录页深色与 860×620 浏览器检查通过。当轮参考端登录态和深色主题未观察，真实扫码未验证。
- 2026-10-25 设置搜索：`pnpm typecheck`、`pnpm build`、Prettier、ESLint、`git diff --check` 通过；浏览器 1000×700 验证搜索框居中且仅设置页显示、跨账号/传输/开放平台结果、结果点击切换分类、空结果、清除与 Escape、离开设置清空、未登录状态和深色；860×620 验证不遮挡品牌。真实 Tauri 1000×700 验证输入「下载」返回两条结果、结果点击切到传输设置并清空搜索、在搜索框内拖拽不移动窗口、在标题栏空白处拖拽仍可移动窗口；测试后窗口位置已恢复。
- 2026-10-25 深色与表格：`pnpm typecheck`、`pnpm build`、Prettier、ESLint、`git diff --check` 通过；浏览器 1000×700 验证深色 files/cloud/recycle/downloads/settings 五页、亮/深色选中行底色与 4px 左竖条、云下载弹层打开/关闭/下拉 BT/Escape/遮罩/失败保留/成功关闭，弹层颜色采样为面板 `#2b2b2b`、输入区 `#222222`、次要按钮 `#373737`、禁用主按钮 `#434343`、遮罩 `#161c22`；控制台仅保留已知 devPreview `getCurrentWebview` 错误。真实 Tauri 1000×700 核对深色页面底色、标题栏和侧边栏；未登录无法打开云下载弹层，真实账号写操作待验。
- 2026-10-26 目录选择器：`pnpm typecheck`、`pnpm build`、Prettier、ESLint、`git diff --check` 通过；浏览器验证打开/切换目录后完整可见、当前目录名、面包屑返回、确认写回目录 ID、关闭弹层后状态清理、分页加载更多（临时限制每页 10 项模拟 57 项数据）、深色面板采样 `#222222`/`#3a3a3a`；控制台无错误。真实 Tauri 未登录，目录选择器真实接口待验。
- 迁移前 README 记录：2026-10-24 `pnpm typecheck`、`pnpm build`、`pnpm test` 通过，105 个 Rust 测试通过、1 个钥匙串测试 ignored。这是历史记录，不覆盖之后的并发改动。
- 下一轮优先按用户指定的一个功能/页面继续；有 app_id 后从登录与只读列表开始真实验收，再到写操作、传输和视频。
