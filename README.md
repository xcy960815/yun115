# Yun115

独立第三方 115 网盘桌面客户端，macOS / Apple Silicon 优先。使用 Tauri 2、Vue 3、TypeScript、Vite、Naive UI、Rust 和 pnpm。

功能开发与样式对齐都在推进。现有代码包含认证、文件管理、传输、云下载、视频与桌面集成，但**真实账号验收尚未完成**。模块完成度、限制和下一步见 [当前状态](docs/temporary/current-status.md)，不能把页面存在或编译通过视为功能已验收。

## 快速开始

环境：macOS 11+、Node.js ≥22.12、pnpm 10.x、Rust stable ≥1.85（edition 2024）、Xcode Command Line Tools。具体配置以项目 manifests 为准。

```sh
pnpm install
pnpm tauri dev
```

启动直接进入主界面，无需 app_id 即可浏览页面和本地设置。申请到自己的 app_id 后，在「设置 → 开放平台」配置，再主动扫码登录；未登录不请求受保护云盘数据。应用不内置或借用其他应用的身份。

`pnpm dev` 只启动 Vite，浏览器开发样例仅供布局观察；原生能力与真实 IPC 用 `pnpm tauri dev` 验证。

## 检查与打包

```sh
pnpm typecheck
pnpm build
pnpm test
pnpm tauri build
```

`pnpm build` 是类型检查与前端构建；`pnpm tauri build` 才生成桌面 `.app/.dmg`，位于 `src-tauri/target/release/bundle/`。命令影响、局部检查和 hooks 见 [命令入口](.agents/core/commands.md)，按 [验证规则](.agents/core/verification.md) 选择必要检查，无需每轮全部执行。

钥匙串冒烟测试默认 ignored，显式运行会访问系统钥匙串；普通文档或样式检查不需要运行。历次测试、签名和体积数字保存在 [历史 README](docs/archive/readme-before-agent-restructure.md)，不代表当前工作区已验证。

## 应用图标

根目录图标源文件在 `assets/`：

- `assets/app-icon.png`：用于 `pnpm tauri icon` 生成 `src-tauri/icons/` 与打包图标
- `assets/app-icon-source.png`：设计原稿（如需再导出）

重新生成打包图标：

```sh
pnpm tauri icon assets/app-icon.png
```

浏览器页签图标仍使用 `public/icons/app-icon.svg`。

## AI 与文档入口

- [AGENTS.md](AGENTS.md)：AI 默认入口，按任务选择模块，不要求全量阅读。
- [.agents/README.md](.agents/README.md)：稳定规则导航，分为 `core/`、`modules/`、`standards/`。
- [当前状态](docs/temporary/current-status.md)：当前实现、阻塞与待验收项。
- [历史索引](docs/archive/README.md)：旧设计、验收与逐功能逆向证据，按需追溯。

## 安全与限制

凭证在 Rust 与系统钥匙串管理，前端不接收 token、pick_code 或真实签名地址。控制请求使用官方开放平台；上传 OSS、下载数据流与视频本地代理的边界见对应模块。破坏性操作保留确认，本地下载不覆盖既有文件。

当前分享功能未接入。自动更新已接入 `tauri-plugin-updater` 与配置占位（`src-tauri/tauri.conf.json` → `plugins.updater`），但**尚未配置可用的更新端点与签名私钥**：发布前需用 `pnpm tauri signer generate` 重新生成密钥对、替换 `pubkey`、填写 `endpoints`，构建时设置 `TAURI_SIGNING_PRIVATE_KEY`，并将 `bundle.createUpdaterArtifacts` 设为 `true`；占位公钥对应的私钥未保留，不能用于正式签名。上传已支持跨重启分片续传（重启后进行中任务标为可重试中断，重试时合并本地/远端分片继续）；视频实际播放与真实账号链路仍待验收。开放平台服务状态需实际确认，不以历史公告作当前结论。

参考基线包括 115-plus-desktop、115-free 与 115-Desktop 1.5.6 的架构/行为观察。参考项目只读，不是运行时依赖；不复制其身份、凭证或专有代码/素材，复用开源代码需保留相应许可。
