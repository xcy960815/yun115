> 历史归档（2026-10-24 整理）：保留原记录的时间与结论，不作为现行指令或当前验收结果。当前入口见 [AGENTS.md](../../../AGENTS.md)。

# 115 Free Next 项目规则

独立第三方 115 网盘 macOS 桌面客户端。技术栈与目录边界见 [ARCHITECTURE.md](ARCHITECTURE.md)，当前进度见 [AGENT-STATE.md](AGENT-STATE.md)，功能与阶段蓝图见 [analysis/rewrite-blueprint.md](analysis/rewrite-blueprint.md)。

## 会话接续

- 开始任务前先读 `AGENT-STATE.md`；需要历史细节时再读其中链接的记录。
- 每个可验收阶段结束、需求变化或发现阻塞时更新 `AGENT-STATE.md`，同步受影响的 `README.md`、`ARCHITECTURE.md` 或蓝图。
- 区分用户要求、已验证事实、历史记录与建议下一步。没有验收证据的功能不得标为完成。
- 记录不得包含账号、文件名、目录名、文件 ID、token、refresh_token、pick_code、下载 URL、app_secret。
- 先检查错误前提、逻辑跳跃与信息缺失，独立判断并指出风险；不得为了迎合用户宣称功能完整。

## 硬性约束

### 协议

- 只调用 115 官方开放平台 `/open/...` 接口。
- 唯一非 `/open/` 例外：官方 PKCE 文档列出的 `https://qrcodeapi.115.com/get/status/`，仅用于扫码状态轮询。
- `app_id` 必须来自运行时配置注入；禁止硬编码，禁止使用参考应用、官方应用或他人的 app_id。
- 禁止 Cookie、私有接口、官方 app 的授权/激活/反调试/完整性校验逻辑。
- 不复制 115-desktop 的代码、资源、图标或文案。115-plus-desktop 为 MIT，如直接复用代码必须保留版权声明；优先重写，不整体搬运。
- 官方 API 不支持的功能标记为“不支持”，不做假按钮或模拟成功。

### 凭证与敏感数据

- token、refresh_token、pick_code、下载 URL 只能存在于 Rust 主进程和系统钥匙串。
- 前端只接收展示字段与任务 ID；不接收 token、pick_code、下载 URL、SHA-1。
- 禁止把上述敏感字段放进 Vue 状态、Pinia 持久化、Tauri 事件、日志、任务 JSON 或错误消息。
- 钥匙串写入失败必须显式报错，禁止回退明文。
- 错误返回前脱敏；不把原始服务端消息直接展示给用户。
- 日志只记录阶段、错误码与计数，不记录账号、文件名、目录名、文件 ID、URL、请求头或请求体。

### 破坏性操作

- 删除、永久删除、清空回收站、覆盖文件等操作必须二次确认。
- 清空回收站必须单独确认，说明会影响全部项目。
- 不得在用户既有云端数据上测试破坏性操作；只使用自建测试对象。
- 本地下载绝不覆盖已有文件；临时文件与原子落盘规则见蓝图。

## 分层与代码边界

- `src` 只负责展示与交互，经类型化 IPC 包装调用 Tauri；不发起 115 网络请求，不接触敏感字段。
- `src-tauri/src/commands.rs` 与 `lib.rs` 的 `run` 只做薄壳：命令注册、参数校验、事件转发、窗口与系统能力。业务规则不得写在 Tauri command 里。
- `src-tauri/src` 内业务模块（`app`/`auth`/`files`/`download`/`storage`/`keychain` 等）是纯 Rust 核心逻辑，不依赖 Tauri API；`commands.rs`/`lib.rs` 的 `run` 只做薄壳。
- Tauri 事件只传展示字段、任务 ID、进度数字与状态码，不传敏感字段。
- 不使用 `tauri-plugin-http`。所有 115 请求由 Rust 发起。
- 首期不引入 SQLite；任务与设置使用原子写入的 JSON。队列复杂后再评估。
- 不引入 Naive UI、Tailwind、hls.js、自动更新、上传 OSS 等首期外依赖。新增依赖前说明用途、体积与安全影响，并等待确认。

## 代码取舍

1. 只增必要代码；每一行都要对应新的业务行为。
2. 不新增只改名、只转发、只重复下层判断的函数或类型。
3. 不写防御性兜底；类型已保证的值不判空，不可能的分支不补。
4. 不用 `any`；`unknown` 只在错误边界出现并收窄后消费。
5. 命名、注释密度与写法跟周围代码一致。
6. 注释只写“为什么”，不写“做了什么”；不留 TODO、调试日志、注释代码。
7. 删代码时连带删 import、类型与仅它使用的辅助代码。
8. 早返回优于嵌套；语义不同的相似路径保持分开。
9. 不做清单外的顺手改动；发现问题写进汇报。
10. 不靠格式化或 `lint --fix` 修风格；代码本身要符合规范。

## 验证

| 改动类型            | 至少验证                                                  |
| ------------------- | --------------------------------------------------------- |
| 仅文档              | 核对文件列表与 `git status`，不跑测试                     |
| 前端界面/交互       | `pnpm typecheck`、`pnpm build`，说明手动验证路径          |
| IPC 契约            | 前端类型检查、Rust 测试、应用内实际调用                   |
| Rust core 协议/映射 | `pnpm test`，含字段校验、错误归一化与脱敏用例             |
| 鉴权/凭证           | 全部测试、打包、钥匙串真实读写、真实账号登录与重启恢复    |
| 下载引擎            | 断流、断点、SIGKILL 恢复、字节与 SHA-1 对比，真实文件验收 |
| 依赖/打包配置       | 锁文件安装、类型检查、全部测试、macOS 打包与签名校验      |
| release 配置        | 打包、启动、体积测量、CSP 与 capabilities 核对            |

- 不能把“编译通过”当作功能验收。
- 未验证内容必须明确写出原因与影响。
- Tauri macOS 不具备 Electron CDP 式的现成 UI 自动化；需要提前设计手动或辅助功能测试方案。不得假设 115-free 的 CDP 脚本可复用。

## 打包与体积纪律

- 首期只打 arm64；x86_64 单独打包；不做 universal binary。
- macOS 应用包目标 ≤ 25 MB，DMG 目标 ≤ 30 MB，前端构建产物目标 ≤ 2 MB gzip。
- 超过 30 MB 必须停止加功能，先做依赖审计。
- 每完成一个里程碑记录应用包、DMG 与前端产物体积。
- 不打包 Chromium、Node、WebView 运行时、ffmpeg。
- 只保留一个 HTTP 栈；避免重复 reqwest 版本。
- release 使用 LTO、strip、codegen-units=1、opt-level="s" 或 "z"、panic="abort"。

## 安全配置

- `tauri.conf.json` 不得设置 `csp: null`。
- 只开放必要的 capabilities；不引入 `tauri-plugin-http`。
- 不开放 `http://*.115.com`；CSP 不允许前端连接外部域名。
- release 不启用 devtools；不使用远程页面；前端只加载本地构建产物。
- 前端不把 token 写入 localStorage、sessionStorage 或 Pinia 持久化。

## 必须先确认

- 新增依赖、改变 API 契约、鉴权流程、全局安全配置、环境变量。
- 任何 git commit / push / 远程操作。
- 在真实账号执行破坏性操作，尤其是清空回收站。
- 结束用户正在运行的应用实例或替换其产物。

## 参考仓库

只读参考，不修改：

- `/Users/opera/Documents/my-repositories/115-free`
- `/Users/opera/Documents/my-repositories/115-plus-desktop`
