# 项目地图

Yun115 是 macOS 优先的独立第三方 115 客户端，使用 Tauri 2、Vue 3、TypeScript、Vite、Naive UI、Rust 和 pnpm。首期目标是 Apple Silicon；其他平台不能因编译配置存在就视为已支持。

## 真实调用链

`页面/组件 → composables → src/api/desktop.ts → commands.rs → AppCore/任务管理器 → Rust 业务模块 → 网络/钥匙串/本地文件`

| 入口                                                     | 职责                                      |
| -------------------------------------------------------- | ----------------------------------------- |
| `src/App.vue`、`src/router/index.ts`                     | 应用框架、导航、路由与会话入口            |
| `src/pages/`、`src/components/`                          | 页面交互与播放器等组件                    |
| `src/composables/`                                       | 会话、传输状态、事件订阅与确认交互        |
| `src/api/desktop.ts`                                     | 类型化 IPC 与前端展示契约                 |
| `src/ui/naive.ts`、`src/style.css`                       | Naive UI 主题和公共样式                   |
| `src-tauri/src/lib.rs`、`commands.rs`                    | Tauri 初始化、命令注册、管理器与事件接线  |
| `src-tauri/src/app.rs`                                   | 核心业务入口与鉴权编排                    |
| `auth.rs`、`files.rs`、`offline.rs`、`video.rs`          | 开放平台业务；路径均位于 `src-tauri/src/` |
| `download.rs`、`upload.rs`、`plan.rs`                    | 任务管理、传输与下载计划                  |
| `http.rs`、`error.rs`、`json.rs`                         | HTTP、错误归一化、不可信响应解析          |
| `storage.rs`、`keychain.rs`、`tray.rs`、`video_proxy.rs` | 设置、凭证、系统集成、本地媒体代理        |

页面不承接凭证或直接请求 115；IPC 命令不复制核心业务。改动契约时同时检查 Rust 返回结构、前端类型和实际消费方。业务错误保留可识别的本地错误码，不直接展示上游原文。

## 阅读边界

- 先沿目标调用链定位，再扩展到实际关联模块；不按目录顺序扫完整项目。
- 当前实现与工作区差异是定位事实的依据；若与稳定规则冲突，先判断是回归、规则过期还是未完成工作，不静默选边。
- 功能已在开发，样式对齐另行推进。页面存在、IPC 已注册、测试通过分别只证明各自范围。
- 参考应用和其他仓库只提供证据，不是运行时依赖，也不自动定义本项目需求。
