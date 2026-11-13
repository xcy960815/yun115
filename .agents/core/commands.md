# 命令入口

执行前核对根目录 `package.json`、Rust manifest 与工作区差异。以下是文档整理时的命令语义，实际 scripts 为准。

环境：macOS、Node.js ≥22.12、pnpm 10.x、Rust stable（edition 2024 要求 ≥1.85）、Xcode Command Line Tools；打包目前以 arm64 为目标。

| 命令                 | 用途与影响                                                                     |
| -------------------- | ------------------------------------------------------------------------------ |
| `pnpm install`       | 安装依赖，会执行项目生命周期脚本                                               |
| `pnpm dev`           | Vite 前端开发服务，端口 1420；浏览器展示不等于 Tauri 联调                      |
| `pnpm tauri dev`     | Vite + Rust + 原生窗口，可能写入本机应用数据                                   |
| `pnpm typecheck`     | Vue/TypeScript 类型检查，不生成发布包                                          |
| `pnpm build`         | 类型检查 + Vite 产物，写 `dist/`；不是桌面打包                                 |
| `pnpm test:accounts` | 独立临时 Vite 缓存下的合成 IPC、账号状态与页面渲染回归；不访问真实账号或钥匙串 |
| `pnpm test`          | Cargo 测试；不代表真实账号或 WKWebView 验收                                    |
| `pnpm tauri build`   | 前端与 Rust release 构建，生成 `.app/.dmg`，耗时较长                           |
| `pnpm lint`          | 全仓库 ESLint **自动修复**，不宜用作局部只读检查                               |
| `pnpm format`        | 全仓库 Prettier **写入**，可能覆盖其他 AI 的格式差异                           |
| `pnpm lint:rust`     | 所有 target 的 Clippy，警告视为错误                                            |
| `pnpm fmt:rust`      | Cargo 全量格式化，会写入 Rust 源文件                                           |

局部检查优先使用：

```sh
pnpm exec eslint <本轮前端文件>
pnpm exec prettier --check <本轮文档或前端文件>
cargo fmt --manifest-path src-tauri/Cargo.toml --all --check
cargo test --manifest-path src-tauri/Cargo.toml <相关测试名过滤>
```

`pnpm build` 可用于前端变更验证，本项目没有 guibiao 的 Nuxt 构建禁令。先确认正在运行的进程和产物路径，不擅自停止用户开发窗口、覆盖已安装应用或启动同 bundle ID 的发布包。

Husky pre-commit 执行 `lint-staged` 和 Rust 格式检查；commit-msg 执行 commitlint。提交前检查暂存差异，不绕过 hooks。钥匙串冒烟测试默认 ignored；显式运行会访问系统钥匙串，不属于文档或普通 UI 改动的必要检查。
