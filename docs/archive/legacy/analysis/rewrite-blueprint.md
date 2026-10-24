> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../../AGENTS.md)。

# 115 Free Next 重写蓝图

日期：2026-10-20（2026-10-21 更新）。状态：M0/M1 已完成并验收；M2 代码与打包已完成，真实账号验收待用户自有 app_id 与扫码；M3 下载（单文件、多选批量、文件夹递归、暂停/继续、并发与限速、任务持久化与跨重启恢复）已实现（2026-10-21，见第 11 节），真实下载验收待开放平台可用；M4 之后未开始。

本文是范围、边界与验收的总入口。项目规则见 [../AGENTS.md](../project-rules.md)，模块与真实调用链见 [../ARCHITECTURE.md](../ARCHITECTURE.md)，当前进度见 [../AGENT-STATE.md](../AGENT-STATE.md)。

## 1. 目标与非目标

### 目标

- 用 Tauri 2 + Vue 3 + TypeScript + Vite + Rust stable + pnpm 重写一个 macOS 优先的 115 网盘桌面客户端。
- 只使用 115 官方开放平台 `/open/...` 接口，实现免费、可安装、可真实操作自有账号的客户端。
- 首期覆盖：扫码鉴权、文件浏览、下载、写操作、回收站、macOS 基础能力。
- 安全与质量按 115-free 的纪律执行；产品行为与页面按 115-desktop 1.5.6 的观察结果对齐；桌面架构借鉴 115-plus-desktop，但不整体 fork，也不继承其安全模型。
- 体积是硬指标：应用包 ≤ 25 MB，DMG ≤ 30 MB，前端 ≤ 2 MB gzip。

### 非目标

- 不承诺复现 115-desktop 全部功能，尤其是依赖 Cookie、私有接口、第三方站点或支付/授权逻辑的部分。
- 不为上传、视频、云下载、WebDAV、STRM、ED2K 等首期外功能做假入口或模拟成功。
- 不改变 115 服务端会员权限、配额或限流；客户端免费不等于服务端权限免费。
- 不做账号切换、多账号并行、自动更新、公证分发（截至 M1）。
- 不读取、迁移或共享 Electron 版的登录凭证、数据目录或单实例状态。

## 2. 三方基线

| 基线              | 角色                                                                    | 采用                                                                                    | 不采用                                                                                                                   |
| ----------------- | ----------------------------------------------------------------------- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| 115-plus-desktop  | 架构参考：Tauri 2、Vue 3、TypeScript、Rust 桌面壳、下载/上传模块组织    | 目录分层、Rust 侧下载引擎思路、Tauri 命令/事件薄壳、窗口状态与单实例                    | `csp: null`、`devtools` feature、`tauri-plugin-http`、Pinia 持久化凭证、SQLite 首期方案、Naive UI/Tailwind、整体代码搬运 |
| 115-desktop 1.5.6 | 功能与产品行为参考：8 个侧栏页面、文件管理、下载、写操作、回收站、设置  | 页面信息架构、操作路径、列与筛选项、确认语义、逐项结果展示                              | 代码、资源、图标、文案；Cookie 扩展；分享/转存/预览/解压；授权/激活/反调试/完整性校验；付费引导                          |
| 115-free          | 安全与质量基线：官方 API 约束、token 隔离、测试、真实账号验收、打包纪律 | 凭证只在主进程/钥匙串、协议白名单、错误脱敏、真实账号验收、破坏性操作单独确认、逐项测试 | Electron/safeStorage 实现、React 界面、CDP 自动化假设、把“编译通过”当验收                                                |

### 决策原则

功能重复时按以下优先级取舍：

1. 安全与契约：115-free 更优。
2. 下载/上传引擎和文件浏览 UI：115-plus 更优的部分可借鉴。
3. 产品行为与页面：115-desktop 是基线。

### 许可证

- 115-plus-desktop 为 MIT。若直接复用其代码，必须保留版权与许可声明；默认优先重写。
- 115-desktop 为参考观察对象，不复制任何代码、资源、图标或文案。
- 本项目当前未声明开源许可证；在用户确认前不添加许可证文件，也不对外分发。

## 3. 技术栈与结构

```text
.
├── src/                      Vue 3 + TS：页面、组件、类型化 IPC 包装
├── src-tauri/
│   ├── src/                  Tauri 薄壳：commands、events、window、system
│   ├── src/                  Rust 核心与 Tauri 薄壳（原 crates/core 已并入）
│   ├── capabilities/         最小权限
│   └── tauri.conf.json       CSP、窗口、打包
├── index.html
├── package.json
└── vite.config.ts
```

- M2 前端依赖：`vue`、`@tauri-apps/api`；开发依赖：`vite`、`@vitejs/plugin-vue`、`typescript`、`vue-tsc`、`@tauri-apps/cli`。未引入前端路由、Pinia、组件库或二维码库。
- M2 Rust 依赖：`tauri` 2、`serde`、`serde_json`、`reqwest` 0.13（macOS 系统 TLS、系统代理）、`tokio`、`thiserror`、`keyring`、`sha2`、`base64`、`url`、`qrcode`、`uuid`、`tauri-plugin-single-instance`、`tauri-plugin-window-state`。
- M1 实际只引入 `tauri`、`single-instance`、`window-state`、`serde`、`keyring`、`thiserror`、`uuid`；M2 已按批准范围加入上述认证与文件浏览依赖。
- 首期不引入 SQLite、Naive UI、Tailwind、hls.js、上传 OSS、自动更新、`tauri-plugin-http`、`tauri-plugin-pinia`。新增依赖必须说明用途、体积与安全影响并等待确认。
- 只保留一个 HTTP 栈；不同时引入 `reqwest` 0.11/0.12/0.13 或额外 HTTP 客户端。

## 4. 模块边界

```text
Vue
  -> src/api/*.ts
  -> Tauri commands
  -> src-tauri/src 核心模块
       auth / http / files / storage / keychain / app
  -> 115 official API / keychain / filesystem / network
```

### core 模块

| 模块                | 负责                                                                                                                   | 不负责                        |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| `auth`              | app_id 校验、PKCE、二维码、轮询、取消、token 交换、刷新、恢复、退出                                                    | UI 文案、窗口、钥匙串权限弹窗 |
| `http`              | 官方 host/path 白名单、请求映射、Authorization、响应字段校验、错误归一化、限流退避                                     | 业务状态机、文件系统          |
| `files`             | 列表、详情、路径、分页、排序、筛选、写操作、回收站                                                                     | token 生命周期、UI 确认       |
| `download` / `plan` | 队列、单流断点、暂停/继续、动态并发、限速、批量、递归计划、URL 重解析（当前由用户重试触发）、SHA-1、原子发布、任务恢复 | 前端进度渲染、保存对话框      |
| `storage`           | 设置/任务 JSON、原子写入、权限、路径清洗、版本迁移                                                                     | 凭证存储                      |
| `keychain`          | 钥匙串读写与删除、service/account 命名空间                                                                             | token 业务规则                |

### Tauri 层

只做：参数形状校验、命令注册、事件转发、窗口/单实例/托盘等系统能力、错误码映射。禁止在 command 里写目录遍历、重试、token 刷新、分段拼接等业务规则。

### 前端

只做：展示、交互、导航、UI 状态、确认对话框。所有 115 请求由 Rust 发起；前端不接触 token、pick_code、下载 URL、SHA-1。

## 5. 功能矩阵

状态口径：`must` = 首期交付；`later` = 首期后评估或用户明确批准；`unsupported` = 官方开放接口无法支持；`excluded` = 规则或范围禁止。

### 5.1 must（首期）

#### 鉴权

| 功能                 | 官方接口/依据                                                     | 验收要点                                                                                  |
| -------------------- | ----------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| app_id 运行时配置    | 本地配置                                                          | 缺失时提示配置；代码库无默认值；不得借用他人/参考应用 ID                                  |
| 手机扫码登录         | `/open/authDeviceCode`、`/get/status/`、`/open/deviceCodeToToken` | 二维码内容只在本机编码；状态等待/扫描/确认/失效/取消；5 分钟本地总时限                    |
| PKCE                 | 官方 PKCE 文档                                                    | verifier 只在 Rust；challenge 为 SHA-256 URL-safe Base64；verifier 43–128 字符            |
| 轮询与取消           | `/get/status/` 唯一例外                                           | 长轮询、超时、取消、关闭弹窗后不迟到写凭证                                                |
| token 换取/刷新/恢复 | `/open/deviceCodeToToken`、`/open/refreshToken`                   | 钥匙串原子保存；重启恢复；并发刷新合并；40140117 不删凭证；40140116/40140119 要求重新登录 |
| 退出登录             | 本地                                                              | 清除本机凭证；说明不等于撤销服务端授权；换 app_id 前先退出                                |

#### 文件管理

| 功能                   | 官方接口                    | 验收要点                                                              |
| ---------------------- | --------------------------- | --------------------------------------------------------------------- |
| 文件/文件夹列表        | `GET /open/ufile/files`     | 根目录 cid=0；fid/pid/fc/fn/fs/upt/ism 等字段校验；文件 ID 保持字符串 |
| 路径导航/返回上级/刷新 | 同上                        | 路径与分页一致；刷新后清空选择；错误不伪装为空目录                    |
| 分页                   | 同上                        | offset/limit；界面每页 20/50/100；文档最大 1150 不一次性放开          |
| 排序                   | 同上                        | 文件夹置顶、名称、时间、大小等；服务端排序参数与界面一致              |
| 类型/星标筛选          | 同上                        | 类型映射与“仅星标”；筛选变化回到第一页                                |
| 文件详情               | `GET /open/folder/get_info` | 展示字段；文件夹包含数量；不向前端返回 pick_code/sha1                 |
| 列表视图               | 本地                        | 先做列表；网格可后置                                                  |

#### 下载

| 功能                     | 依据                                                    | 验收要点                                                                                                                           |
| ------------------------ | ------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| 单文件下载               | `GET /open/folder/get_info`、`POST /open/ufile/downurl` | 系统保存对话框；取消不产生任务；下载完成后 SHA-1 一致                                                                              |
| 多选批量下载             | 同上 + 列表                                             | 一次选择保存目录；最多 500 项；逐项任务/错误；取消不产生任务                                                                       |
| 文件夹递归下载           | 列表 + 详情 + 下载地址                                  | 逐层分页；还原相对目录；最多 500 文件、2,000 目录与截断提示；名称清洗；空目录不重建                                                |
| 暂停/继续/取消/重试      | 本地                                                    | `paused` 状态；暂停刷盘并保留 `.part`；继续等旧 worker 退出后复用分片；取消清理 `.part`；重试重新解析地址                          |
| 断点恢复/任务持久化      | 本地 JSON                                               | `queued/downloading` 重启后恢复为 queued 并自动续传，`paused` 保持暂停；未刷盘字节不标记完成；任务记录无 URL/pick_code/token/SHA-1 |
| SHA-1 校验               | 官方详情                                                | 大写归一化为小写；失败不发布完成文件                                                                                               |
| 并发数/限速              | 本地设置                                                | 默认 3 任务并行（范围 1–5）；全局限速 0 或 128–1,048,576 KiB/s；动态生效并持久化                                                   |
| 完成后打开               | Tauri opener                                            | 只打开任务 ID 对应的已发布文件/目录                                                                                                |
| 不覆盖/文件名清洗/防穿越 | 本地                                                    | 已存在目标返回 `TARGET_EXISTS`；计划内重名追加序号；拒绝 `..`、绝对路径、反斜杠、超长组件与符号链接逃逸                            |

#### 写操作

| 功能          | 官方接口                  | 验收要点                                                 |
| ------------- | ------------------------- | -------------------------------------------------------- |
| 新建文件夹    | `POST /open/folder/add`   | pid + 名称；长度与分隔符校验；刷新                       |
| 重命名        | `POST /open/ufile/update` | file_id + file_name；刷新                                |
| 星标/取消星标 | 同上                      | star=1/0；批量逐个请求时限制数量                         |
| 移动          | `POST /open/ufile/move`   | file_ids + to_cid；禁止移动到自身/子目录                 |
| 复制          | `POST /open/ufile/copy`   | pid + file_id + `nodupli`（官方字段）                    |
| 删除          | `POST /open/ufile/delete` | 移入回收站；二次确认；逐项结果                           |
| 逐项结果      | 服务端返回                | 成功数、失败项、失败码；部分失败必须展示；不能只提示成功 |

#### 回收站

| 功能      | 官方接口                        | 验收要点                                             |
| --------- | ------------------------------- | ---------------------------------------------------- |
| 列表/分页 | `GET /open/rb/list`             | 扁平 data 解析；tid 与项目 id 一致；保留 15 天提示   |
| 还原      | `POST /open/rb/revert`          | 二次确认；逐项结果；刷新                             |
| 永久删除  | `POST /open/rb/del`             | 二次确认；逐项结果                                   |
| 清空      | `POST /open/rb/del`（不传 tid） | 单独确认；说明影响全部项目；不对用户既有数据执行验收 |

#### macOS 基础能力

| 功能              | 验收要点                                                       |
| ----------------- | -------------------------------------------------------------- |
| 系统保存/目录选择 | 使用 dialog 插件；取消返回明确结果                             |
| 系统钥匙串        | service `com.115free.desktop.next`；写入/恢复/删除；不降级明文 |
| 单实例            | 第二次启动唤起已有窗口；与 Electron 版互不影响                 |
| 窗口状态          | 位置/大小跨启动恢复                                            |
| 数据目录隔离      | 与 Electron 版不共享 app data 目录                             |

### 5.2 later（首期后，需重新确认）

- 全盘/子目录搜索（官方接口权限待核验）。
- 收藏夹、快捷入口、最近访问。
- 批量重命名、批量星标优化。
- 网格/缩略图视图、图片预览。
- 目录树、拖拽移动、快捷键。
- 系统托盘、关闭到托盘、开机自启、静默启动。
- 推送/通知、传输完成后关机。
- 代理设置、下载计划、限速配置细化。
- 多账号/账号切换。
- 自动更新（需引入 updater 并重新评估体积与签名）。
- 上传：文件/目录、分片、秒传、断点、队列（M6）。
- 视频播放、字幕、播放进度（M6）。
- 云下载/离线下载、BT、配额（M6）。
- WebDAV、STRM、ED2K、MCP、RSS、第三方资源站（M6 或排除）。
- 主题、字体、背景、Dock 图标等个性化（M5）。

### 5.3 unsupported（官方开放接口不支持）

| 功能                                                    | 原因                                                 |
| ------------------------------------------------------- | ---------------------------------------------------- |
| 分享文件、批量分享、分享列表管理                        | 115-desktop 自述需手动 Cookie；不在 `/open/...` 范围 |
| 转存 115 分享链接                                       | 同上                                                 |
| 文档预览                                                | 同上                                                 |
| 压缩包在线解压                                          | 同上                                                 |
| 依赖 Cookie 的搜索/接口                                 | 规则禁止                                             |
| 密码保护回收站的还原/永久删除                           | 开放接口不提供密码参数；只能提示风险                 |
| 参考应用的“生成 ED2K/导出 SHA1/目录树/STRM”等未核验工具 | 未确认属于 `/open/...`；不承诺                       |
| 参考应用的第三方资源站、磁力搜索、TMDB 整理、ISO 试用   | 非开放平台能力或需第三方服务                         |

对于 unsupported，界面只能说明“不支持/需要 Cookie，故不实现”，不得放置可点击的假按钮。

### 5.4 excluded（规则或范围禁止）

| 功能/内容                                        | 原因                     |
| ------------------------------------------------ | ------------------------ |
| 参考应用的授权、激活、会员/试用、付费解锁        | 规则禁止移植             |
| 反调试、完整性校验、加密更新通道                 | 规则禁止                 |
| 使用参考应用/官方应用/他人的 app_id              | app_id 必须运行时注入    |
| Cookie、私有接口、抓包得到的接口                 | 只允许官方 `/open/...`   |
| 复制 115-desktop 的代码、资源、图标、文案        | 独立实现                 |
| 远程页面、`tauri-plugin-http`、release devtools  | 安全基线                 |
| 上传、视频、云下载等首期外功能直接开工           | 需 M6 单独确认范围与体积 |
| 在真实账号执行清空回收站或对既有数据做破坏性测试 | 风险纪律                 |

## 6. 安全不变量

1. **单入口**：所有 115 请求经 core 的 `http` 模块；host/path 白名单写死；前端不能传任意 URL/header。
2. **凭证不出 Rust**：token、refresh_token、pick_code、下载 URL 只存在于 Rust 内存与钥匙串；SHA-1 不进入前端。
3. **钥匙串优先**：凭证写入失败即失败，不回退 JSON、不写日志、不弹明文。service 固定 `com.115free.desktop.next`。
4. **app_id 注入**：无内置默认值；缺失时只提示配置；更换 app_id 前要求退出本地登录。
5. **协议白名单**：只允许 `/open/...`；唯一例外是扫码状态 `/get/status/`；禁止 Cookie 与私有接口。
6. **前端无网络**：CSP 不允许外部连接；不使用 Tauri HTTP 插件；不加载远程页面。
7. **错误脱敏**：上游消息不直达 UI；错误码映射；不得包含文件名、目录名、ID、URL、token。
8. **日志最小化**：只记阶段、错误码、计数；不记请求体/响应体/Authorization/URL/文件名/ID。
9. **任务记录最小化**：不存 pick_code、下载 URL、token、SHA-1；恢复时重新解析。
10. **不覆盖**：下载发布使用“不存在才创建”；同名追加序号；临时文件与目标同目录。
11. **路径安全**：拒绝 `..`、绝对路径、盘符/分隔符注入；限制长度；校验父目录；防止符号链接逃逸。
12. **破坏性确认**：删除/永久删除/清空均二次确认；清空单独确认；测试只用自建对象。
13. **最小权限**：capabilities 只绑定主窗口并给必要权限；release 无 devtools；单实例与窗口状态不扩大攻击面。
14. **供应链**：新增依赖先审计用途、版本、许可证、体积与重复 HTTP/加密栈；锁文件固定。

### 轻量威胁模型

| 威胁                            | 防线                                               |
| ------------------------------- | -------------------------------------------------- |
| 前端 XSS/恶意 DOM 读取凭证      | 凭证从未进入前端；CSP 限制脚本与连接               |
| 恶意/被篡改的服务端响应注入 URL | Rust 端字段校验、host/path 白名单、URL scheme 校验 |
| 本机其他进程读取 token          | 系统钥匙串 ACL；不在磁盘写明文；任务 JSON 0600     |
| 日志/崩溃报告泄露隐私           | 统一脱敏；不记录请求体；错误码稳定                 |
| 下载路径穿越/覆盖               | 文件名清洗、父目录校验、原子不覆盖发布             |
| 误删云端数据                    | 二次确认、逐项结果、自建测试对象、清空单独确认     |
| 依赖体积/漏洞                   | 预算、依赖审计、单一 HTTP 栈、锁文件               |

## 7. 协议与错误归一化

### 已知接口

| 域     | 接口                                                                                                   | 备注                                         |
| ------ | ------------------------------------------------------------------------------------------------------ | -------------------------------------------- |
| 鉴权   | `/open/authDeviceCode`、`/get/status/`、`/open/deviceCodeToToken`、`/open/refreshToken`                | 状态路径是唯一例外                           |
| 文件   | `GET /open/ufile/files`、`GET /open/folder/get_info`                                                   | 列表 cid=0；详情含 pick_code/sha1，只在 Rust |
| 下载   | `POST /open/ufile/downurl`                                                                             | 表单 pick_code；返回 URL 只在 Rust           |
| 写操作 | `/open/folder/add`、`/open/ufile/update`、`/open/ufile/move`、`/open/ufile/copy`、`/open/ufile/delete` | 复制字段 `nodupli`                           |
| 回收站 | `/open/rb/list`、`/open/rb/revert`、`/open/rb/del`                                                     | 清空不传 tid；列表 data 为扁平对象           |
| 后续   | `/open/ufile/search`、`/open/offline/*`、`/open/video/*`、`/open/upload/*`                             | 未核验/未实现，不承诺                        |

- API host 固定为 `https://proapi.115.com` 与 `https://passportapi.115.com`；扫码状态例外固定为 `https://qrcodeapi.115.com/get/status/`。
- 所有响应在网络边界做字段校验；类型不符、缺字段、额外未知结构不得静默通过。
- 文件 ID / tid 保持字符串，避免长整数精度丢失。

### 已知平台行为

| 行为                  | 处理                                                                    |
| --------------------- | ----------------------------------------------------------------------- |
| `406` 瞬时拒绝        | 非授权类请求有限退避（参考 1s、3s，两次）；授权错误不重试；阈值未文档化 |
| 详情 SHA-1 大写       | 网络边界统一小写                                                        |
| `20018`               | 语义未确定；保留错误并提示重试，不推断为登录失效                        |
| `40140116`/`40140119` | 清除凭证并要求重新登录                                                  |
| `40140117`            | 刷新过频；保留凭证，退避后重试                                          |
| 回收站扁平 data       | 解析 offset/limit/count/rb_pass 与其余项目；校验 id 一致                |
| 清空回收站            | 复用 `/open/rb/del` 且不传 tid，不自造接口                              |
| 密码保护回收站        | 开放接口无密码参数；操作可能失败，需提示                                |

### 错误码

本地稳定码至少包括：

```text
AUTH_REQUIRED / AUTH_CANCELLED / AUTH_EXPIRED
RATE_LIMITED / NETWORK / UPSTREAM_REJECTED
INVALID_INPUT / INVALID_QUERY / INVALID_APP_ID
INVALID_DOWNLOAD_SETTINGS / CANCELLED / NOT_FOUND
KEYCHAIN / STORAGE / IO
TASK_UNKNOWN / TASK_CONFLICT / TASK_STORAGE / DOWNLOAD_BUSY / BATCH_TOO_LARGE
SAVE_PATH_INVALID / TARGET_EXISTS / DOWNLOAD_INCOMPLETE / SHA1_MISMATCH / LOCAL_FILE
VERIFY_FAILED / PARTIAL_FAILURE
```

UI 只显示本地码对应的中文说明；不得拼接上游原始消息。批量操作必须携带逐项结果，不能只返回 `ok`。

## 8. 下载引擎设计（M3）

### 状态机

> 实施记录（2026-10-21）与本章的差异记录在第 11 节“M3 下载 → M3 实施状态”。核心差异：单任务单流、无分段/ETag 强校验探测、无自动 URL 重解析；并发默认 3（范围 1–5），全局限速可配置；暂停/继续、批量与递归已落地。

```text
queued -> downloading -> completed
   |           |  \-> paused -> queued
   |           \-> failed -> queued（重试）
   \-> cancelled
downloading -> failed（校验失败不发布）
```

### 核心规则

- 单任务单流；默认 3 个任务并行，范围 1–5；全局速率限制默认关闭，范围 128–1,048,576 KiB/s；并发与限速变更立即作用于等待中任务。
- Range 续传以 `.part` 长度为准；服务端不支持 Range（200 且 offset>0）时清空 `.part` 从头重下；不做 ETag 强校验探测。
- 进度按块更新并每 200 毫秒节流；暂停时 flush + `sync_all` 并保留 `.part`；取消删除 `.part`；重试重新解析下载地址。
- 完成后计算 SHA-1（官方详情预期值），字节数或 SHA-1 不一致不发布并清理分片；发布使用 `hard_link` 不覆盖已存在目标。
- URL 失效（403/过期/断流）不自动重解析，错误归一化为本地码后由用户重试；授权错误不重试。
- 递归计划：逐层分页读目录，收相对路径；名称清洗到 200 字节；计划内重名追加序号；最多 500 文件、扫描 2,000 目录；空目录不还原；父目录按需创建；返回截断标记。
- 批量：最多 500 项；目标根目录规范化；拒绝绝对路径、`.`/`..`、空段、反斜杠、超长组件与符号链接逃逸；一次串行保存全部记录，逐项返回任务或错误。
- 任务恢复：任务记录保存 task_id、file_id、展示名、目标路径、总大小、状态、时间；恢复时重新取详情与 URL，不存敏感字段。`queued/downloading` 恢复为 queued 并自动续传，`paused` 保持暂停，终态原样展示；续传进度以 `.part` 长度为准。
- 事件：实际为 `download:progress`，只带任务 ID、展示字段、已下载/总字节、状态与本地错误码；文件名/路径由快照命令提供。

### 失败与用户提示

- 网络/限流：可重试；界面显示“稍后重试”，不显示 URL。
- 鉴权：自动恢复的 queued 任务失败并提示重新登录；paused 任务保持暂停；登录后手动重试。
- 校验失败：删除 `.part` 并返回本地错误；不把失败文件发布为目标文件。
- 磁盘空间不足：写入错误归一化为 `LOCAL_FILE`，不破坏已有文件；未做开始前空间预检。
- 取消：删除临时文件，任务记录保留为 `cancelled` 终态（跨重启只展示、不自动恢复）。

## 9. 存储与迁移

- `settings.json`：版本号、app_id（非秘密）、下载并发、限速、界面偏好（后续）。M3 实际字段为 `downloadConcurrency`（默认 3，1–5）与 `downloadRateLimitKib`（默认 0，0 或 128–1,048,576）；旧文件缺字段按默认值加载。
- `downloads/tasks.json`：版本号、任务数组；只含恢复所需本地元数据。首版为 version 1，字段为任务 ID、file_id、展示名、目标路径、状态、已下载/总字节、创建时间；目录 0700、文件 0600；终态记录上限 200 条。
- 原子写入：同目录临时文件 -> 写入 -> fsync -> rename；失败保留旧文件。任务记录写入串行化，避免多个 worker 争用同一临时文件；批量入队一次保存，失败回滚本批新任务。
- 权限：目录 0700、文件 0600；不把任务文件放进用户可见下载目录。
- 损坏：保留原文件并报 `STORAGE`；不静默重置。任务记录的实现偏离：损坏或版本不兼容时重命名为 `tasks.corrupt-<时间戳>.json` 后从空列表启动，因为下载历史不应阻断应用启动；设置文件仍按 `STORAGE` 处理。
- 迁移：JSON 带 `version`；升级只做显式、可测试的迁移；不兼容时提示导出/重置，不自动删除任务。下载设置新增字段使用 serde 默认值保持旧文件兼容。
- 恢复语义：`queued/downloading` → `queued` 自动续传；`paused` → `paused` 等手动继续；`completed/cancelled/failed` 原样展示；启动时未登录的自动恢复任务失败，paused 不失败。
- 首期不引入 SQLite；若队列规模证明 JSON 不足，再单独评估。

## 10. 体积预算

| 指标               | 目标              | 硬阈值           | 测量             |
| ------------------ | ----------------- | ---------------- | ---------------- |
| macOS arm64 `.app` | ≤ 25 MB           | 30 MB 停止加功能 | `du -sh`         |
| `.dmg`             | ≤ 30 MB           | 30 MB            | `du -sh`         |
| 前端产物           | ≤ 2 MB gzip       | 2 MB             | 逐文件 gzip 求和 |
| 架构               | arm64             | 不做 universal   | `lipo -info`     |
| HTTP 栈            | 1 个 reqwest 版本 | 出现重复即审计   | `cargo tree`     |

约束：

- 不打包 Chromium、Node、WebView 运行时、ffmpeg。
- release：LTO、strip、codegen-units=1、opt-level="s"/"z"、panic="abort"（M1 已配置）。
- 只启用实际使用的 Tauri feature；不默认开启 devtools。
- 每个里程碑记录一次三项体积；超过阈值先审计依赖，不加功能。
- 前端不引入组件库/图标库，除非完成体积对比并经确认。

## 11. 阶段与验收

### M0 蓝图

交付：README、AGENTS、ARCHITECTURE、AGENT-STATE、本蓝图。

验收：三方基线、模块边界、功能矩阵、安全不变量、体积预算、阶段验收、风险、参考路径齐全；不写业务功能。

### M1 可运行骨架

交付：官方 Tauri 2 + Vue 3 + TS 模板改造；应用启动；一个 Rust command 被 Vue 调用；macOS `.app`/`.dmg`；体积记录；钥匙串读写冒烟；临时产品名与 bundle ID；隔离确认。

验收：

- `pnpm typecheck`、`pnpm build` 通过。
- `pnpm tauri build` 生成 `.app` 与 `.dmg`。
- 实际启动打包应用，界面显示 Rust 命令返回的版本；钥匙串测试通过。
- 记录 `.app`、`.dmg`、前端 gzip 体积。
- 核对 app data 目录、钥匙串 service、单实例命名空间与 Electron 版不同。
- 未验证项明确写出。

**M1 完成后曾按约定停止；M2 已获用户批准并实施。**

M1 实测（2026-10-20）：

| 项目         | 结果                                                     |
| ------------ | -------------------------------------------------------- |
| `.app`       | 3.2 MB（du）；主程序 3,221,072 bytes；arm64              |
| `.dmg`       | 1.5 MB（du）；1,526,611 bytes；`hdiutil verify` 通过     |
| 前端         | 27,882 bytes gzip                                        |
| 签名         | ad-hoc；`codesign --verify --deep --strict` 通过；未公证 |
| 打包应用启动 | 通过；界面显示 Rust 命令返回的 0.1.0                     |
| 钥匙串       | 应用内写入/回读/删除通过，条目已清理                     |
| 单实例       | 第二次启动只保留一个进程；与 Electron 版同时运行不冲突   |
| 窗口状态     | 重启后位置与 1120×761 尺寸恢复                           |
| 数据目录     | `com.115free.desktop.next` 与旧版 `115 Free` 分离        |
| 115 接口     | 0 次调用；无 app_id                                      |

### M2 鉴权 + 文件列表

交付：

- core auth：app_id 配置、PKCE、二维码、轮询、取消、token 换取、刷新、钥匙串、恢复、退出。
- 前端登录页/状态、app_id 缺失提示。
- 文件列表、路径导航、上级、刷新、分页、排序、类型/星标筛选、详情。

验收：

- Rust 单元/集成测试覆盖 PKCE、状态机、取消、刷新合并、401 码、钥匙串失败、字段校验、错误脱敏。
- 真实账号扫码登录；重启恢复；token 过期刷新；退出后清除本机凭证。
- 真实目录列表、两层子目录、路径导航、排序、筛选、详情；分页不足时如实说明。
- 前端网络请求为零；事件与状态无 token/pick_code/SHA-1；打包与体积记录。
- app_id 缺失时不能发起二维码请求。

#### M2 实施状态（2026-10-20）

已实现：

- 运行时 app_id 设置；缺失时只显示首次设置页，不请求设备码。
- PKCE、设备码、二维码 SVG data URL、状态轮询、取消、5 分钟本地超时。
- token 换取、刷新互斥与合并保护、钥匙串恢复、退出；40140116/40140119 清凭证，40140117 保留凭证。
- 文件列表、路径导航、上级、刷新、分页、排序、类型/星标筛选、详情；详情 DTO 剔除 `pick_code`、SHA-1 与缩略图字段。
- 固定官方 host、禁止重定向、406/429 非授权请求 1 秒/3 秒两次退避、稳定本地错误码。
- 21 个 Rust 单元测试通过；钥匙串显式集成测试通过；`pnpm typecheck`、`pnpm build`、`cargo fmt --check`、`pnpm tauri build` 均通过。
- 打包应用启动并完成 `app_bootstrap` IPC；应用数据目录实际为 0700。
- 打包应用界面已用合成测试值提交 app_id，验证 `save_app_id` 的 camelCase IPC、`settings.json` 实际 0600 与重启恢复；测试后删除设置，未发起二维码或 115 请求。
- `.app` 3.8 MB、`.dmg` 1,866,779 bytes、前端 33,583 bytes gzip；arm64、ad-hoc 签名验证通过。
- `dist` 无 115 域名；CSP 仍禁止外部连接；前端类型与状态不含 token、pick_code、下载 URL、SHA-1。

尚未完成：

- 用户自己的 app_id 未提供；没有从 `115-desktop`、`115-free` 或 `115-plus-desktop` 提取 app_id。
- 未进行真实扫码、token 换取、token 重启恢复、过期刷新、退出清理验收。
- 未验证真实目录列表、两层子目录、真实分页、排序、筛选与详情。
- 已用合成测试值验证 `save_app_id` 的 camelCase IPC、设置持久化与重启恢复；未验证真实 app_id 的开放平台权限。
- 未验证 ad-hoc 签名变化后的钥匙串 ACL 行为。

因此 M2 只能标记为“代码与打包完成”，不能标记为真实账号验收通过。

### M3 下载

交付：单文件、多选、文件夹递归；队列；暂停/继续/取消/重试；断点；SHA-1；任务持久化；并发与限速；打开文件/目录。

验收：

- 单元/集成：状态机、暂停/继续、动态并发槽、批量路径穿越/符号链接、逐项错误、递归上限与重名、任务持久化、设置边界；断流、503、Range 不支持与 ETag 变化尚无自动化或真实流覆盖。
- 真实文件：核对字节与 SHA-1；暂停/继续；批量与递归；限速实际效果；重启后恢复；任务记录不含 URL/pick_code/token/SHA-1；无 `.part` 残留（成功/取消路径）。
- 不覆写已存在文件；取消保存/目录对话框不产生任务。
- 记录体积。

#### M3 实施状态（2026-10-21，完整下载范围）

已实现单文件、多选批量、文件夹递归、暂停/继续、并发与限速、任务持久化与恢复；范围经用户批准（`sha1` crate、dialog/opener 插件、直接做到 UI 与对话框）：

- 与本项目场景的差异（有意裁剪，非完成）：单任务单流（无 4 MiB 分段、无 4 连接、无 ETag 强校验探测）；并发默认 3、范围 1–5；全局限速 0 或 128–1,048,576 KiB/s；`downloads:progress` 实际实现为 `download:progress`。
- 下载：Range/续传以临时文件长度为准；服务端不支持 Range（200 且 offset>0）时清空 `.part` 从头重下；续传重读已落盘分片重建 SHA-1，不持久化中间摘要；单块读停滞 30 秒判失败。
- 发布：写完 flush + `sync_all`，字节数与 SHA-1 均匹配后 `fs::hard_link` 不覆盖发布并删除临时文件；已有目标报 `TARGET_EXISTS`。蓝图“校验失败保留 `.part`”改为 SHA-1 不一致即删除，避免重试永远失败；取消删除 `.part`，记录保留为 `cancelled`。
- 暂停/继续：任务状态增加 `paused`；暂停置状态并发信号，worker 在块读取/限速等待处 flush + `sync_all` 后退出，保留 `.part`；继续重新排队，新 worker 等旧 worker 退出后复用分片。取消可中断排队与下载；重试在旧 worker 仍持锁时返回 `DOWNLOAD_BUSY`。
- 并发/限速：共享 `DownloadLimits` 驱动动态 `SlotGate` 和全局 `RateGate`；保存设置后立即生效；旧设置文件缺字段按 3/0 加载。
- 批量：`download_batch` 最多 500 项，目标根目录规范化，拒绝绝对路径、`.`/`..`、空段、反斜杠、超长组件与符号链接逃逸；父目录按需创建；逐项返回任务或错误；一次串行保存，失败回滚本批。
- 递归：`plan_folder_download` 分页读取，最多 500 文件、扫描 2,000 目录；名称清洗到 200 字节；计划内重名追加序号；返回截断标记；空目录不重建。计划不取下载地址，选择目录后再批量入队。
- 任务持久化：`downloads/tasks.json` version 1，字段为任务 ID、file_id、展示名、目标路径、状态、已下载/总字节、创建时间；目录 0700、文件 0600，临时文件 + fsync + rename，写入串行化；不保存 token/refresh_token/pick_code/下载 URL/SHA-1；终态记录超过 200 条时清理最旧项。入队、暂停/继续、取消、重试、worker 结束时保存，进度不刷盘。
- 恢复：`queued/downloading` 恢复为 `queued` 并自动续传；`paused` 保持暂停；终态原样展示；损坏记录保留为 `tasks.corrupt-<时间戳>.json` 后空列表启动。同目标活动任务冲突返回 `TASK_CONFLICT`，旧记录中的重复活动目标只保留一个可恢复。启动时未登录的自动恢复任务以 `AUTH_REQUIRED` 失败，登录后手动重试；paused 不失败。
- 已知限制：已有目标不自动追加序号；批量内重复相对路径报 `TASK_CONFLICT`；反斜杠相对路径被拒绝；暂停可能在取 token/下载地址/HTTP 请求期间等待请求结束；限速按实际写入字节计费，取消等待可能短暂占用预算；父目录符号链接只在入队时检查，存在本机 TOCTOU 风险。
- 验证：53 个 Rust 测试（另 1 个钥匙串测试默认忽略），覆盖状态机、暂停/继续、动态并发槽、批量路径/符号链接/逐项错误、递归上限与重名后缀、`queued`/`paused` 恢复、设置默认值/边界/旧文件兼容，以及既有地址解析与任务持久化测试；`pnpm typecheck`、`pnpm build`、`pnpm tauri build`、`codesign --verify --deep --strict` 通过；`.app` 4300 KB、`.dmg` 2,066,831 bytes、前端 gzip 合计 37,818 bytes。
- 真实断流、Range 不支持、连接中断后 SIGKILL 重启续传、真实文件字节/SHA-1、真实暂停/批量/递归/限速仍待真实验收。

### M4 写操作 + 回收站

交付：新建、重命名、星标、移动、复制、删除；回收站列表、还原、永久删除、清空；逐项结果。

验收：

- 测试覆盖请求字段、参数校验、逐项解析、部分失败、脱敏、密码保护提示。
- 真实账号只用自建测试对象验证非破坏性操作；删除/还原/永久删除经用户单独确认；回收站数量恢复，无残留。
- 清空回收站不在既有数据上执行；实现与自动化测试通过，真实执行需用户单独确认。
- 逐项结果在界面展示；不能只提示“成功”。

### M5 UI 与桌面壳

交付：对齐 115-desktop 的主页、传输、回收站、设置；托盘/关闭到托盘、单实例、窗口状态；搜索、收藏夹、批量重命名等增强。

验收：逐页对照参考应用、键盘/鼠标路径、空态/错误态；打包应用手动验收；体积记录；搜索等新接口先核验权限。

### M6 可选功能

上传、视频、云下载等，必须另行确认范围、接口权限与体积预算。未确认前不写代码、不加依赖、不放假入口。

## 12. 测试与验收策略

- Rust core：单元 + 集成，不依赖 Tauri；协议 fixtures 从 115-free 用例抽取为语言无关 JSON，清除真实数据。
- Tauri 层：参数校验、错误映射、事件载荷脱敏；业务规则不在这里。
- 前端：typecheck、构建；关键状态用组件测试（若引入测试框架需确认）或手动检查。
- 打包：`pnpm tauri build`、启动、签名校验（当前本地临时签名）、体积。
- 真实账号：登录、列表、下载、写操作、回收站；破坏性操作自建对象；清空单独确认。
- 脱敏检查：任务 JSON、日志、错误、事件、文档中搜索 token/URL/pick_code/文件名/ID 特征。
- 体积检查：每个里程碑记录三项数字并与阈值比较。

### macOS UI 自动化评估

- Tauri 在 macOS 使用 WKWebView；Electron CDP 脚本不可复用。
- `tauri-driver` 主要面向 Linux/Windows WebDriver，不假设 macOS 可用。
- 首选：把业务规则放进可测 core；打包应用用手动清单 + 截图 + macOS Accessibility API 辅助检查。
- 需要点击/读文本时，评估 AppleScript/System Events 辅助功能权限；不能把辅助功能脚本写入发布产物。
- 若后续引入 UI 测试工具，先做体积/维护成本评估并经确认。

## 13. 风险清单

| 风险                          | 影响                           | 缓解                                                         |
| ----------------------------- | ------------------------------ | ------------------------------------------------------------ |
| 自有 app_id 权限未知          | 登录/接口可能不可用            | 运行时配置；先核验官方文档与账号权限；不硬编码               |
| 开放平台 2026-08 调整/暂停    | 真实验收与 M3 下载可能继续受阻 | 只按官方开放平台契约实现；恢复前不做假功能；持续核对官方公告 |
| 开放平台限流/406 阈值未文档化 | 批量/递归失败                  | 有限退避、并发上限、逐项错误、可重试                         |
| 刷新过频 40140117             | 误删凭证/登录中断              | 合并刷新、退避、保留凭证                                     |
| 下载 URL 有效期/一次性        | 断点恢复失败                   | 用 file_id 重新解析；失败重试；不持久化 URL                  |
| 大目录递归                    | 任务爆炸/限流                  | 500 文件/2,000 目录上限、分页、截断提示、逐项错误            |
| 写操作只返回整体状态          | 无法展示部分失败               | 解析逐项数组；无数组时刷新核对，不宣称全部成功               |
| 回收站密码保护                | 还原/删除失败                  | 明确提示；不伪造成功                                         |
| 清空回收站不可逆              | 数据永久丢失                   | 单独确认；不对既有数据测试                                   |
| Tauri UI 自动化弱             | 回归依赖手工                   | core 测试最大化；手动清单；Accessibility 辅助                |
| 未签名钥匙串 ACL              | 打包后读取提示/失败            | 稳定签名；发布前验证；失败显式提示                           |
| 未公证                        | Gatekeeper 警告                | 分发前单独处理签名/公证                                      |
| 体积膨胀                      | 超过 30 MB                     | 每阶段测量；依赖审计；不引入 UI 库/额外 HTTP                 |
| 重复 reqwest 版本             | 体积与行为分裂                 | `cargo tree` 检查；统一版本                                  |
| WKWebView 差异                | CSS/JS 行为不同                | 只做本地标准前端；打包应用逐页验证                           |
| 敏感日志                      | 隐私泄露                       | 统一错误码；日志白名单；验收时搜索检查                       |
| 任务 JSON 含文件名/ID         | 本机隐私                       | 0600、最小字段、文档不记录、必要时可清理                     |
| 单实例开发/打包差异           | 双开或无法唤起                 | 打包应用实测；单实例插件注册顺序                             |
| 自动更新缺失                  | 升级需手动                     | 首期明确；后续单独评估                                       |
| 参考行为观察不全              | 交互偏差                       | 以功能清单为基线；未观察项不宣称一致                         |
| 官方接口变更                  | 功能失效                       | 网络边界校验；错误归一化；fixtures 回归                      |
| 误用参考代码/资源             | 许可证/合规风险                | 只读参考；重写；保留 MIT 声明（如复用）                      |

## 14. 参考文件路径

### 115-free（只读）

- `/Users/opera/Documents/my-repositories/115-free/AGENTS.md`
- `/Users/opera/Documents/my-repositories/115-free/AGENT-STATE.md`
- `/Users/opera/Documents/my-repositories/115-free/ARCHITECTURE.md`
- `/Users/opera/Documents/my-repositories/115-free/IMPLEMENTATION-SCOPE.md`
- `/Users/opera/Documents/my-repositories/115-free/analysis/115-desktop-1.5.6/feature-inventory.md`
- `/Users/opera/Documents/my-repositories/115-free/analysis/qr-login-scope.md`
- `/Users/opera/Documents/my-repositories/115-free/analysis/cloud-file-browsing.md`
- `/Users/opera/Documents/my-repositories/115-free/analysis/cloud-download.md`
- `/Users/opera/Documents/my-repositories/115-free/analysis/cloud-batch-download.md`
- `/Users/opera/Documents/my-repositories/115-free/analysis/cloud-write-operations.md`
- `/Users/opera/Documents/my-repositories/115-free/packages/sdk`（协议与测试 fixtures 来源）

### 115-plus-desktop（只读）

- `/Users/opera/Documents/my-repositories/115-plus-desktop/README.md`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/LICENSE`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src-tauri/Cargo.toml`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src-tauri/tauri.conf.json`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src-tauri/src/download/`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src-tauri/src/upload/`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src/components/FileExplorer/`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src/store/user.ts`
- `/Users/opera/Documents/my-repositories/115-plus-desktop/src/utils/http/`

### 官方文档入口（分析时已核对）

- PKCE 与设备码：`https://www.yuque.com/115yun/open/shtpzfhewv5nag11`
- 文件列表：`https://www.yuque.com/115yun/open/kz9ft9a7s57ep868`
- 文件详情：`https://www.yuque.com/115yun/open/rl8zrhe2nag21dfw`
- 下载地址：`https://www.yuque.com/115yun/open/um8whr91bxb5997o`
- 写操作与回收站文档入口见 `analysis/cloud-write-operations.md`

官方文档可能更新；M2 开工时已重新核对，不把本蓝图的字段当成永久契约。

## 15. 未决问题与 M2 进入条件

### 未决

- 用户自有 app_id 与开放平台权限范围；是否已开通文件列表、下载、写操作、回收站。
- 官方详情/下载地址的 host 集合与 URL 有效期；是否需要在 core 做更严格的 host 白名单。
- 写操作逐项结果的真实返回结构；部分失败时服务端是否返回逐项数组。
- 搜索接口的权限与参数；首期是否仍后置。
- macOS 签名/公证身份；未签名构建下钥匙串 ACL 的稳定性。
- 是否接受“任务 JSON 保存 file_id 与文件名”这一最小本地元数据；如不接受，需要改为不持久化或加密。
- Tauri macOS UI 测试的最终方案（手动 + Accessibility 辅助的范围）。
- 是否在 M5 引入托盘；托盘图标与菜单需要单独设计。

### M2 开工条件与实施结果

1. 用户已明确批准进入 M2。
2. app_id 运行时配置方式已实现；未硬编码，未使用参考应用或官方应用的值。
3. 已核对官方 PKCE、文件列表、详情接口与错误码；真实接口仍待自有 app_id 验证。
4. 已确认依赖：`reqwest 0.13`、`tokio`、`serde_json`、`sha2`、`base64`、`url`、`qrcode`；体积在预算内。
5. 已确认钥匙串 service `com.115free.desktop.next`、account `auth-session` 与 session JSON 格式。
6. auth 状态机、错误码、命令载荷与只读文件契约已实现并测试。

M2 代码已按上述边界落地；真实账号验收仍需用户自己的 app_id 与扫码。
